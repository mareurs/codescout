//! The MCP side of the launcher as a state machine: lines in, lines out, no I/O
//! and no clock.
//!
//! The router keeps the ids of the open requests, in both directions, so that a
//! change of server can fall between two requests. Its own requests have the ids
//! `codescout-launcher-<n>`, and an answer is its own only when it comes from the
//! child that was asked.

use serde_json::{json, Value};

/// Who a line goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum To {
    Client,
    Current,
    Next,
}

/// One line to write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Out {
    pub to: To,
    /// Without the `\n`.
    pub line: Vec<u8>,
}

/// The answer of the current child to `codescout/swapReady`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ready {
    Yes { session: Option<String> },
    No { why: String },
}

const LIST_CHANGED: &str = "notifications/tools/list_changed";
const INITIALIZED: &str = "notifications/initialized";
const DIED: &str = "codescout ended during this call and was started again; the call may have taken effect, check before you repeat it";
const NO_SWAP_READY: &str = "this server does not know swapReady";

/// How far the next child has come.
#[derive(Debug)]
enum Greeting {
    /// Asked `initialize` under this id.
    Initialize(Value),
    /// Asked `tools/list` under this id.
    ToolsList(Value),
    /// It listed one tool or more.
    Proven,
}

/// The MCP side between one client and its current child, with a next child
/// beside it while there is one.
#[derive(Debug, Default)]
pub struct Router {
    /// The client's `initialize`, replayed to each next child.
    initialize: Option<Value>,
    /// The client's `notifications/initialized`.
    initialized: Option<Value>,
    /// Ids of the client's requests that have no answer yet.
    client_open: Vec<Value>,
    /// Ids of the current child's requests that the client has not answered.
    server_open: Vec<Value>,
    tool_calls: u64,
    /// The number in the last id of the router's own.
    own_ids: u64,
    /// Id of the `swapReady` that the current child has not answered.
    ready_asked: Option<Value>,
    ready: Option<Ready>,
    next: Option<Greeting>,
}

impl Router {
    pub fn new() -> Self {
        Self::default()
    }

    /// A line of the client. The caller holds the client's lines while no child
    /// is current.
    pub fn from_client(&mut self, line: Vec<u8>) -> Vec<Out> {
        let passes = match serde_json::from_slice::<Value>(&line) {
            // A batch is one line: it goes on if any member of it does.
            Ok(Value::Array(members)) => {
                let mut passes = members.is_empty();
                for member in &members {
                    passes |= self.client_message(member);
                }
                passes
            }
            Ok(message) => self.client_message(&message),
            Err(_) => true,
        };
        pass(passes, To::Current, line)
    }

    /// A line of the current child.
    pub fn from_current(&mut self, line: Vec<u8>) -> Vec<Out> {
        let passes = match serde_json::from_slice::<Value>(&line) {
            Ok(Value::Array(members)) => {
                members.iter().for_each(|member| self.child_message(member));
                true
            }
            Ok(message) if self.is_ready_answer(&message) => false,
            Ok(message) => {
                self.child_message(&message);
                true
            }
            Err(_) => true,
        };
        pass(passes, To::Client, line)
    }

    /// A line of a child that is not current. Nothing of it reaches the client:
    /// only the answers to the greeting are read.
    pub fn from_next(&mut self, line: Vec<u8>) -> Vec<Out> {
        let Ok(message) = serde_json::from_slice::<Value>(&line) else {
            return Vec::new();
        };
        if message.get("method").is_some() {
            return Vec::new();
        }
        let id = id_of(&message);
        match &self.next {
            Some(Greeting::Initialize(asked)) if id == Some(asked) => {
                if message.get("result").is_none() {
                    self.next = None;
                    return Vec::new();
                }
                let initialized = self
                    .initialized
                    .clone()
                    .unwrap_or_else(|| json!({"jsonrpc": "2.0", "method": INITIALIZED}));
                let list = self.own_id();
                let request = json!({"jsonrpc": "2.0", "id": list, "method": "tools/list"});
                self.next = Some(Greeting::ToolsList(list));
                vec![write(To::Next, &initialized), write(To::Next, &request)]
            }
            Some(Greeting::ToolsList(asked)) if id == Some(asked) => {
                let listed = message["result"]["tools"]
                    .as_array()
                    .is_some_and(|tools| !tools.is_empty());
                self.next = listed.then_some(Greeting::Proven);
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    /// Open requests in both directions. The router's own do not count.
    pub fn in_flight(&self) -> usize {
        self.client_open.len() + self.server_open.len()
    }

    pub fn tool_calls_seen(&self) -> u64 {
        self.tool_calls
    }

    pub fn client_name(&self) -> Option<&str> {
        self.initialize.as_ref()?["params"]["clientInfo"]["name"].as_str()
    }

    /// Whether the client said `notifications/initialized`.
    pub fn initialized(&self) -> bool {
        self.initialized.is_some()
    }

    /// Asks the current child whether it can be replaced. Nothing while a
    /// question to it has no answer.
    pub fn ask_ready(&mut self) -> Vec<Out> {
        if self.ready_asked.is_some() {
            return Vec::new();
        }
        let id = self.own_id();
        let request = json!({"jsonrpc": "2.0", "id": id, "method": "codescout/swapReady"});
        self.ready_asked = Some(id);
        self.ready = None;
        vec![write(To::Current, &request)]
    }

    pub fn take_ready(&mut self) -> Option<Ready> {
        self.ready.take()
    }

    /// Starts the greeting of a new next child: the client's own `initialize`
    /// under an id of the router. Nothing before the client sent one.
    pub fn greet_next(&mut self) -> Vec<Out> {
        self.next = None;
        let Some(mut initialize) = self.initialize.clone() else {
            return Vec::new();
        };
        let id = self.own_id();
        initialize["id"] = id.clone();
        self.next = Some(Greeting::Initialize(id));
        vec![write(To::Next, &initialize)]
    }

    pub fn next_is_proven(&self) -> bool {
        matches!(self.next, Some(Greeting::Proven))
    }

    /// The next child is the current one from here on. Call it when nothing is
    /// in flight.
    pub fn change_over(&mut self) -> Vec<Out> {
        self.next = None;
        self.forget_current();
        vec![list_changed()]
    }

    /// The child that was current before the last change-over is current again.
    /// Call it after [`Router::current_died`], which drops what belonged to the
    /// child that died.
    pub fn take_back(&mut self) -> Vec<Out> {
        vec![list_changed()]
    }

    /// The next child is given up.
    pub fn forget_next(&mut self) {
        self.next = None;
    }

    /// One error for each request of the client that the dead child has not
    /// answered. Nothing is in flight afterwards.
    pub fn current_died(&mut self) -> Vec<Out> {
        self.forget_current();
        self.client_open
            .drain(..)
            .map(|id| {
                let error = json!({"code": -32000, "message": DIED});
                write(
                    To::Client,
                    &json!({"jsonrpc": "2.0", "id": id, "error": error}),
                )
            })
            .collect()
    }

    /// Drops what belongs to one child only: its requests to the client and the
    /// question to it.
    fn forget_current(&mut self) {
        self.server_open.clear();
        self.ready_asked = None;
        self.ready = None;
    }

    /// Books one message of the client. `false`: it answers a request that no
    /// child waits for, so it must not be passed on.
    fn client_message(&mut self, message: &Value) -> bool {
        match (message["method"].as_str(), id_of(message)) {
            (Some(method), Some(id)) => {
                self.client_open.push(id.clone());
                match method {
                    "initialize" => self.initialize = Some(message.clone()),
                    "tools/call" => self.tool_calls += 1,
                    _ => {}
                }
            }
            (Some(INITIALIZED), None) => self.initialized = Some(message.clone()),
            (Some("notifications/cancelled"), None) => {
                close(&mut self.client_open, &message["params"]["requestId"]);
            }
            (None, Some(id)) if is_answer(message) => return close(&mut self.server_open, id),
            _ => {}
        }
        true
    }

    /// Books one message of the current child.
    fn child_message(&mut self, message: &Value) {
        match (message["method"].as_str(), id_of(message)) {
            (Some(_), Some(id)) => self.server_open.push(id.clone()),
            (Some("notifications/cancelled"), None) => {
                close(&mut self.server_open, &message["params"]["requestId"]);
            }
            (None, Some(id)) if is_answer(message) => {
                close(&mut self.client_open, id);
            }
            _ => {}
        }
    }

    /// Takes the current child's answer to `swapReady`, if the message is it.
    fn is_ready_answer(&mut self, message: &Value) -> bool {
        let Some(asked) = &self.ready_asked else {
            return false;
        };
        if !is_answer(message) || id_of(message) != Some(asked) {
            return false;
        }
        let result = &message["result"];
        self.ready = Some(match result["ready"].as_bool() {
            Some(true) => Ready::Yes {
                session: result["session"].as_str().map(str::to_owned),
            },
            Some(false) => Ready::No {
                why: result["why"].as_str().unwrap_or_default().to_owned(),
            },
            None => Ready::No {
                why: NO_SWAP_READY.to_owned(),
            },
        });
        self.ready_asked = None;
        true
    }

    /// An id of the router's own that no open request of the client has.
    fn own_id(&mut self) -> Value {
        loop {
            self.own_ids += 1;
            let id = Value::String(format!("codescout-launcher-{}", self.own_ids));
            if !self.client_open.contains(&id) {
                return id;
            }
        }
    }
}

/// The id of a request or an answer; `null` is none.
fn id_of(message: &Value) -> Option<&Value> {
    message.get("id").filter(|id| !id.is_null())
}

fn is_answer(message: &Value) -> bool {
    message.get("method").is_none()
        && (message.get("result").is_some() || message.get("error").is_some())
}

/// Removes one open request. `false`: none had this id.
fn close(open: &mut Vec<Value>, id: &Value) -> bool {
    let found = open.iter().position(|open| open == id);
    if let Some(at) = found {
        open.remove(at);
    }
    found.is_some()
}

fn pass(passes: bool, to: To, line: Vec<u8>) -> Vec<Out> {
    if passes {
        vec![Out { to, line }]
    } else {
        Vec::new()
    }
}

fn write(to: To, message: &Value) -> Out {
    Out {
        to,
        line: message.to_string().into_bytes(),
    }
}

fn list_changed() -> Out {
    write(
        To::Client,
        &json!({"jsonrpc": "2.0", "method": LIST_CHANGED}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const INIT: &str = r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"claude-code","version":"2.1"}}}"#;
    const INIT_ANSWER: &str = r#"{"jsonrpc":"2.0","id":0,"result":{}}"#;
    const SAID_INITIALIZED: &str = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
    const TOOLS_CHANGED: &str = r#"{"jsonrpc":"2.0","method":"notifications/tools/list_changed"}"#;

    fn bytes(line: &str) -> Vec<u8> {
        line.as_bytes().to_vec()
    }

    fn out(to: To, line: &str) -> Out {
        Out {
            to,
            line: bytes(line),
        }
    }

    fn client(router: &mut Router, line: &str) -> Vec<Out> {
        router.from_client(bytes(line))
    }

    fn current(router: &mut Router, line: &str) -> Vec<Out> {
        router.from_current(bytes(line))
    }

    fn next(router: &mut Router, line: &str) -> Vec<Out> {
        router.from_next(bytes(line))
    }

    fn call(id: &str) -> String {
        format!(r#"{{"jsonrpc":"2.0","id":{id},"method":"tools/call","params":{{"name":"grep"}}}}"#)
    }

    fn answer(id: &str) -> String {
        format!(r#"{{"jsonrpc":"2.0","id":{id},"result":{{}}}}"#)
    }

    fn cancel(id: &str) -> String {
        format!(
            r#"{{"jsonrpc":"2.0","method":"notifications/cancelled","params":{{"requestId":{id}}}}}"#
        )
    }

    fn elicit(id: &str) -> String {
        format!(r#"{{"jsonrpc":"2.0","id":{id},"method":"elicitation/create","params":{{}}}}"#)
    }

    fn died(id: &str) -> Out {
        out(
            To::Client,
            &format!(
                r#"{{"jsonrpc":"2.0","id":{id},"error":{{"code":-32000,"message":"codescout ended during this call and was started again; the call may have taken effect, check before you repeat it"}}}}"#
            ),
        )
    }

    /// A router after the client's `initialize`, its answer and `initialized`.
    fn greeted() -> Router {
        let mut router = Router::new();
        client(&mut router, INIT);
        current(&mut router, INIT_ANSWER);
        client(&mut router, SAID_INITIALIZED);
        router
    }

    /// The id of the request in one line.
    fn id_of(out: &Out) -> String {
        let message: Value = serde_json::from_slice(&out.line).unwrap();
        message["id"].to_string()
    }

    /// Greets the next child and answers until it is proven.
    fn prove_next(router: &mut Router) {
        let initialize = router.greet_next();
        let followers = next(router, &answer(&id_of(&initialize[0])));
        let list = id_of(&followers[1]);
        next(
            router,
            &format!(r#"{{"jsonrpc":"2.0","id":{list},"result":{{"tools":[{{"name":"grep"}}]}}}}"#),
        );
        assert!(router.next_is_proven());
    }

    #[test]
    fn a_request_is_in_flight_until_its_answer() {
        let mut router = greeted();
        assert_eq!(router.in_flight(), 0);
        assert_eq!(
            client(&mut router, &call("1")),
            [out(To::Current, &call("1"))]
        );
        assert_eq!(router.in_flight(), 1);
        assert_eq!(
            current(&mut router, &answer("1")),
            [out(To::Client, &answer("1"))]
        );
        assert_eq!(router.in_flight(), 0);
    }

    #[test]
    fn a_string_id_and_a_number_id_are_two_requests() {
        let mut router = greeted();
        client(&mut router, &call("1"));
        client(&mut router, &call(r#""1""#));
        assert_eq!(router.in_flight(), 2);
        current(&mut router, &answer(r#""1""#));
        assert_eq!(router.in_flight(), 1);
        assert_eq!(router.current_died(), [died("1")]);
    }

    #[test]
    fn a_cancelled_request_is_not_in_flight_and_gets_no_error_when_the_child_dies() {
        let mut router = greeted();
        client(&mut router, &call("1"));
        client(&mut router, &call("2"));
        assert_eq!(
            client(&mut router, &cancel("1")),
            [out(To::Current, &cancel("1"))]
        );
        assert_eq!(router.in_flight(), 1);
        assert_eq!(router.current_died(), [died("2")]);
    }

    #[test]
    fn a_cancelled_request_that_is_answered_all_the_same_leaves_the_count_right() {
        let mut router = greeted();
        client(&mut router, &call("1"));
        client(&mut router, &call("2"));
        client(&mut router, &cancel("1"));
        assert_eq!(
            current(&mut router, &answer("1")),
            [out(To::Client, &answer("1"))]
        );
        assert_eq!(router.in_flight(), 1);
    }

    #[test]
    fn a_request_of_the_server_is_in_flight_until_the_client_answers() {
        let mut router = greeted();
        assert_eq!(
            current(&mut router, &elicit("0")),
            [out(To::Client, &elicit("0"))]
        );
        assert_eq!(router.in_flight(), 1);
        assert_eq!(
            client(&mut router, &answer("0")),
            [out(To::Current, &answer("0"))]
        );
        assert_eq!(router.in_flight(), 0);
    }

    #[test]
    fn a_request_that_the_server_cancels_is_not_in_flight() {
        let mut router = greeted();
        current(&mut router, &elicit("0"));
        assert_eq!(
            current(&mut router, &cancel("0")),
            [out(To::Client, &cancel("0"))]
        );
        assert_eq!(router.in_flight(), 0);
    }

    #[test]
    fn a_late_answer_to_a_dead_child_does_not_reach_the_next_one() {
        let mut router = greeted();
        current(&mut router, &elicit("0"));
        router.current_died();
        assert_eq!(router.in_flight(), 0);
        prove_next(&mut router);
        router.change_over();
        assert_eq!(client(&mut router, &answer("0")), []);
    }

    #[test]
    fn a_late_answer_to_a_replaced_child_does_not_reach_the_new_one() {
        let mut router = greeted();
        current(&mut router, &elicit("0"));
        prove_next(&mut router);
        router.change_over();
        assert_eq!(router.in_flight(), 0);
        assert_eq!(client(&mut router, &answer("0")), []);
    }

    #[test]
    fn a_client_id_equal_to_a_launcher_id_still_reaches_the_client() {
        let mut router = greeted();
        let id = r#""codescout-launcher-1""#;
        client(&mut router, &call(id));
        let ask = router.ask_ready();
        assert_ne!(id_of(&ask[0]), id);
        assert_eq!(
            current(&mut router, &answer(id)),
            [out(To::Client, &answer(id))]
        );
        assert_eq!(router.take_ready(), None);
        assert_eq!(router.in_flight(), 0);

        // An id that only the next child was asked with is the client's too.
        let initialize = router.greet_next();
        let asked_of_next = id_of(&initialize[0]);
        assert_eq!(
            current(&mut router, &answer(&asked_of_next)),
            [out(To::Client, &answer(&asked_of_next))]
        );
        assert!(!next(&mut router, &answer(&asked_of_next)).is_empty());
    }

    #[test]
    fn the_launcher_s_own_request_is_not_in_flight_and_its_answer_stays_inside() {
        let mut router = greeted();
        let ask = router.ask_ready();
        assert_eq!(
            ask,
            [out(
                To::Current,
                r#"{"jsonrpc":"2.0","id":"codescout-launcher-1","method":"codescout/swapReady"}"#
            )]
        );
        assert_eq!(router.in_flight(), 0);
        assert_eq!(router.ask_ready(), []);
        assert_eq!(router.take_ready(), None);
        assert_eq!(
            current(
                &mut router,
                r#"{"jsonrpc":"2.0","id":"codescout-launcher-1","result":{"ready":true,"session":"abc"}}"#
            ),
            []
        );
        assert_eq!(
            router.take_ready(),
            Some(Ready::Yes {
                session: Some("abc".to_string())
            })
        );
        assert_eq!(router.take_ready(), None);
    }

    #[test]
    fn a_no_to_swap_ready_holds_the_reason() {
        let mut router = greeted();
        let id = id_of(&router.ask_ready()[0]);
        current(
            &mut router,
            &format!(
                r#"{{"jsonrpc":"2.0","id":{id},"result":{{"ready":false,"why":"a background job is running"}}}}"#
            ),
        );
        assert_eq!(
            router.take_ready(),
            Some(Ready::No {
                why: "a background job is running".to_string()
            })
        );
    }

    #[test]
    fn an_error_to_swap_ready_is_a_no_and_stays_inside() {
        let mut router = greeted();
        let id = id_of(&router.ask_ready()[0]);
        assert_eq!(
            current(
                &mut router,
                &format!(
                    r#"{{"jsonrpc":"2.0","id":{id},"error":{{"code":-32601,"message":"Method not found"}}}}"#
                )
            ),
            []
        );
        assert_eq!(
            router.take_ready(),
            Some(Ready::No {
                why: "this server does not know swapReady".to_string()
            })
        );
    }

    #[test]
    fn the_greeting_replays_the_client_s_own_initialize_and_hides_the_answers() {
        let mut router = greeted();
        let initialize = router.greet_next();
        assert_eq!(
            initialize,
            [out(
                To::Next,
                &INIT.replace(r#""id":0"#, r#""id":"codescout-launcher-1""#)
            )]
        );
        assert_eq!(router.in_flight(), 0);
        assert!(!router.next_is_proven());
        assert_eq!(
            next(&mut router, &answer(r#""codescout-launcher-1""#)),
            [
                out(To::Next, SAID_INITIALIZED),
                out(
                    To::Next,
                    r#"{"jsonrpc":"2.0","id":"codescout-launcher-2","method":"tools/list"}"#
                ),
            ]
        );
        assert!(!router.next_is_proven());
        assert_eq!(
            next(
                &mut router,
                r#"{"jsonrpc":"2.0","id":"codescout-launcher-2","result":{"tools":[{"name":"grep"}]}}"#
            ),
            []
        );
        assert!(router.next_is_proven());
        assert_eq!(router.in_flight(), 0);
    }

    #[test]
    fn a_second_initialize_replaces_the_saved_one() {
        let mut router = greeted();
        let second = r#"{"jsonrpc":"2.0","id":7,"method":"initialize","params":{"clientInfo":{"name":"other"}}}"#;
        client(&mut router, second);
        assert_eq!(router.client_name(), Some("other"));
        assert_eq!(
            router.greet_next(),
            [out(
                To::Next,
                &second.replace(r#""id":7"#, r#""id":"codescout-launcher-1""#)
            )]
        );
    }

    #[test]
    fn an_empty_tool_list_is_not_proven() {
        let mut router = greeted();
        let initialize = router.greet_next();
        let followers = next(&mut router, &answer(&id_of(&initialize[0])));
        let list = id_of(&followers[1]);
        next(
            &mut router,
            &format!(r#"{{"jsonrpc":"2.0","id":{list},"result":{{"tools":[]}}}}"#),
        );
        assert!(!router.next_is_proven());
    }

    #[test]
    fn a_next_child_that_refuses_the_greeting_gets_nothing_more() {
        let mut router = greeted();
        let id = id_of(&router.greet_next()[0]);
        let refusal =
            format!(r#"{{"jsonrpc":"2.0","id":{id},"error":{{"code":-32000,"message":"no"}}}}"#);
        assert_eq!(next(&mut router, &refusal), []);
        assert!(!router.next_is_proven());
    }

    #[test]
    fn a_forgotten_next_child_is_not_proven_and_not_heard() {
        let mut router = greeted();
        prove_next(&mut router);
        router.forget_next();
        assert!(!router.next_is_proven());
        let id = id_of(&router.greet_next()[0]);
        router.forget_next();
        assert_eq!(next(&mut router, &answer(&id)), []);
    }

    #[test]
    fn after_the_change_over_lines_go_to_the_new_child_and_the_client_reads_list_changed_once() {
        let mut router = greeted();
        prove_next(&mut router);
        assert_eq!(router.change_over(), [out(To::Client, TOOLS_CHANGED)]);
        assert!(!router.next_is_proven());
        assert_eq!(
            client(&mut router, &call("1")),
            [out(To::Current, &call("1"))]
        );
        // What the old child still writes is read as from a child that is not current.
        let late = r#"{"jsonrpc":"2.0","method":"notifications/progress","params":{}}"#;
        assert_eq!(next(&mut router, late), []);
        assert_eq!(next(&mut router, &answer("1")), []);
        assert_eq!(router.in_flight(), 1);
        assert_eq!(
            current(&mut router, &answer("1")),
            [out(To::Client, &answer("1"))]
        );
    }

    #[test]
    fn a_child_that_dies_gives_one_error_per_open_request() {
        let mut router = greeted();
        client(&mut router, &call("1"));
        client(&mut router, &call(r#""two""#));
        client(&mut router, &call("3"));
        current(&mut router, &answer("3"));
        assert_eq!(router.current_died(), [died("1"), died(r#""two""#)]);
        assert_eq!(router.in_flight(), 0);
        assert_eq!(router.current_died(), []);
    }

    #[test]
    fn a_restarted_child_is_greeted_as_next_and_then_changed_over() {
        let mut router = greeted();
        client(&mut router, &call("1"));
        router.ask_ready();
        router.current_died();
        prove_next(&mut router);
        assert_eq!(router.change_over(), [out(To::Client, TOOLS_CHANGED)]);
        assert_eq!(
            client(&mut router, &call("2")),
            [out(To::Current, &call("2"))]
        );
        // The unanswered question to the dead child does not hold back a new one.
        assert_eq!(router.ask_ready().len(), 1);
    }

    #[test]
    fn a_child_greeted_before_the_client_said_initialized_is_told_so_all_the_same() {
        let mut router = Router::new();
        client(&mut router, INIT);
        assert!(!router.initialized());
        let id = id_of(&router.greet_next()[0]);
        assert_eq!(
            next(&mut router, &answer(&id))[0],
            out(To::Next, SAID_INITIALIZED)
        );
    }

    #[test]
    fn the_old_server_taken_back_announces_its_tools() {
        let mut router = greeted();
        prove_next(&mut router);
        router.change_over();
        client(&mut router, &call("1"));
        current(&mut router, &elicit("0"));
        assert_eq!(router.current_died(), [died("1")]);
        assert_eq!(router.take_back(), [out(To::Client, TOOLS_CHANGED)]);
        assert_eq!(router.in_flight(), 0);
        assert_eq!(
            client(&mut router, &call("2")),
            [out(To::Current, &call("2"))]
        );
    }

    #[test]
    fn the_saved_greeting_tells_the_client_s_name_and_state() {
        let mut router = Router::new();
        assert_eq!(router.client_name(), None);
        assert_eq!(router.greet_next(), []);
        client(&mut router, INIT);
        assert_eq!(router.client_name(), Some("claude-code"));
        assert!(!router.initialized());
        client(&mut router, SAID_INITIALIZED);
        assert!(router.initialized());
    }

    #[test]
    fn only_tool_calls_are_counted_as_tool_calls() {
        let mut router = greeted();
        client(
            &mut router,
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#,
        );
        assert_eq!(router.tool_calls_seen(), 0);
        client(&mut router, &call("2"));
        current(&mut router, &answer("2"));
        client(&mut router, &call("3"));
        assert_eq!(router.tool_calls_seen(), 2);
    }

    #[test]
    fn each_member_of_a_batch_counts() {
        let mut router = greeted();
        let requests = format!("[{},{}]", call("1"), call("2"));
        assert_eq!(
            client(&mut router, &requests),
            [out(To::Current, &requests)]
        );
        assert_eq!(router.in_flight(), 2);
        assert_eq!(router.tool_calls_seen(), 2);
        let answers = format!("[{},{}]", answer("1"), answer("2"));
        assert_eq!(current(&mut router, &answers), [out(To::Client, &answers)]);
        assert_eq!(router.in_flight(), 0);
    }

    #[test]
    fn lines_pass_byte_for_byte() {
        let mut router = greeted();
        let request =
            r#"{ "method" : "tools/call","params":{"b":1, "a":2},  "id":1 ,"jsonrpc":"2.0"}"#;
        assert_eq!(client(&mut router, request), [out(To::Current, request)]);
        let reply = r#"{"result": {"z":1,"a": 2}, "id":1, "jsonrpc":"2.0"} "#;
        assert_eq!(current(&mut router, reply), [out(To::Client, reply)]);
    }

    #[test]
    fn a_line_that_is_not_json_goes_to_the_server() {
        let mut router = greeted();
        assert_eq!(client(&mut router, "{oops"), [out(To::Current, "{oops")]);
        assert_eq!(current(&mut router, "noise"), [out(To::Client, "noise")]);
        assert_eq!(router.in_flight(), 0);
    }
}
