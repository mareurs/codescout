//! The MCP side of the launcher as a state machine: lines in, lines out, no I/O
//! and no clock.
//!
//! The router keeps the ids of the open requests, in both directions, so that a
//! change of server can fall between two requests. Its own requests have the ids
//! `codescout-launcher-<n>`, and an answer is its own only when it comes from the
//! child that was asked.
//!
//! The ids of the requests that the children send to the client are unique per
//! child, so that a late answer to one child is never read by another. The first
//! child's pass as they are. A later child's request goes to the client as
//! `codescout-<n>-<its id as JSON>`, `n` being the change-over that brought the
//! child, and the answer goes back under the child's own id.

use serde_json::{json, Value};

use super::took_over::{TookOver, TOOK_OVER};

/// Who a line goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum To {
    Client,
    Current,
    Next,
    /// The child that takes over after a death.
    Taking,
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
const CANCELLED: &str = "notifications/cancelled";
const DIED: &str =
    "codescout ended during this call; it may have run in part, check before you repeat it";
const NO_SWAP_READY: &str = "this server does not know swapReady";

/// A request of the current child that the client has not answered.
#[derive(Debug)]
struct Question {
    /// Its id as the client knows it.
    known: Value,
    /// Its id as the child gave it.
    own: Value,
}

/// What becomes of one message of a line.
enum Verdict {
    AsItCame,
    Changed,
    Dropped,
}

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
    /// The current child's requests that the client has not answered.
    server_open: Vec<Question>,
    /// The number of the current child: 0 for the first, later the number of the
    /// change-over that brought it.
    child: u64,
    /// The number of the child that was current before the last change-over.
    previous_child: u64,
    change_overs: u64,
    tool_calls: u64,
    /// The number in the last id of the router's own.
    own_ids: u64,
    /// Id of the `swapReady` that the current child has not answered.
    ready_asked: Option<Value>,
    ready: Option<Ready>,
    next: Option<Greeting>,
    /// Id of the `tookOver` that the child which takes over has not answered.
    word_asked: Option<Value>,
    /// Its answer: whether it took the word in.
    word_taken: Option<bool>,
}

impl Router {
    pub fn new() -> Self {
        Self::default()
    }

    /// A line of the client. The caller holds the client's lines while no child
    /// is current.
    pub fn from_client(&mut self, line: Vec<u8>) -> Vec<Out> {
        let line = relay(line, |message| self.client_message(message));
        send(To::Current, line)
    }

    /// A line of the current child.
    pub fn from_current(&mut self, line: Vec<u8>) -> Vec<Out> {
        let line = relay(line, |message| {
            // An answer to the word comes here when it is later than the time for it.
            if self.is_ready_answer(message) || self.is_word_answer(message) {
                Verdict::Dropped
            } else {
                self.child_message(message)
            }
        });
        send(To::Client, line)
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

    /// A line of the child that takes over after a death. Only its answer to the word is read.
    pub fn from_taking(&mut self, line: &[u8]) {
        if let Ok(message) = serde_json::from_slice(line) {
            self.is_word_answer(&message);
        }
    }

    /// Tells the child that takes over after a death what the agent must know. Call it after
    /// [`Router::change_over`] or [`Router::take_back`].
    pub fn tell(&mut self, word: &TookOver) -> Vec<Out> {
        let id = self.own_id();
        let request = json!({"jsonrpc": "2.0", "id": id, "method": TOOK_OVER, "params": word});
        self.word_asked = Some(id);
        self.word_taken = None;
        vec![write(To::Taking, &request)]
    }

    /// Whether the child took the word in; `None` while it has not answered.
    pub fn word_taken(&self) -> Option<bool> {
        self.word_taken
    }

    /// A line of the client whose tool calls, resource lists, and project-dependent resource reads
    /// are not run: each gets an error with this text. Static `doc://` resource reads and all
    /// other messages go to the current child.
    pub fn refuse_calls(&mut self, line: Vec<u8>, text: &str) -> Vec<Out> {
        let mut out = Vec::new();
        let line = relay(line, |message| {
            let should_refuse = match message["method"].as_str() {
                Some("tools/call" | "resources/list") => true,
                Some("resources/read") => !message["params"]["uri"]
                    .as_str()
                    .is_some_and(|uri| uri.starts_with("doc://")),
                _ => false,
            };
            if should_refuse {
                if let Some(id) = id_of(message) {
                    out.push(error(id, text));
                    return Verdict::Dropped;
                }
            }
            self.client_message(message)
        });
        out.extend(send(To::Current, line));
        out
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

    /// Whether the client sent its `initialize` and has the answer.
    pub fn initialize_answered(&self) -> bool {
        self.initialize
            .as_ref()
            .is_some_and(|asked| !self.client_open.contains(&asked["id"]))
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
        self.previous_child = self.child;
        self.change_overs += 1;
        self.child = self.change_overs;
        self.forget_current();
        vec![list_changed()]
    }

    /// The child that was current before the last change-over is current again.
    /// Call it after [`Router::current_died`], which drops what belonged to the
    /// child that died.
    pub fn take_back(&mut self) -> Vec<Out> {
        self.child = self.previous_child;
        vec![list_changed()]
    }

    /// The next child is given up.
    pub fn forget_next(&mut self) {
        self.next = None;
    }

    /// Cancels, for the client, each request of the dead child that it has not
    /// answered, and gives one error for each request of the client that the
    /// child has not answered. Nothing is in flight afterwards. The caller reads
    /// the dead child's output to its end first: an answer read after this would
    /// be the client's second one.
    pub fn current_died(&mut self) -> Vec<Out> {
        let mut out: Vec<Out> = self
            .server_open
            .drain(..)
            .map(|question| {
                let params = json!({"requestId": question.known});
                write(
                    To::Client,
                    &json!({"jsonrpc": "2.0", "method": CANCELLED, "params": params}),
                )
            })
            .collect();
        out.extend(self.client_open.drain(..).map(|id| error(&id, DIED)));
        self.forget_current();
        out
    }

    /// Drops what belongs to one child only: its requests to the client and the
    /// questions to it.
    fn forget_current(&mut self) {
        self.server_open.clear();
        self.ready_asked = None;
        self.ready = None;
        self.word_asked = None;
        self.word_taken = None;
    }

    /// Books one message of the client.
    fn client_message(&mut self, message: &mut Value) -> Verdict {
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
            (Some(CANCELLED), None) => {
                close(&mut self.client_open, &message["params"]["requestId"]);
            }
            (None, Some(_)) if is_answer(message) => return self.client_answer(message),
            _ => {}
        }
        Verdict::AsItCame
    }

    /// The client's answer to a request of a child: it goes on only when the
    /// current child waits for it, under the id that the child gave.
    fn client_answer(&mut self, message: &mut Value) -> Verdict {
        let asked = self
            .server_open
            .iter()
            .position(|question| question.known == message["id"]);
        let Some(at) = asked else {
            return Verdict::Dropped;
        };
        let question = self.server_open.remove(at);
        if question.known == question.own {
            return Verdict::AsItCame;
        }
        message["id"] = question.own;
        Verdict::Changed
    }

    /// Books one message of the current child, and gives a later child's request
    /// the id that the client knows.
    fn child_message(&mut self, message: &mut Value) -> Verdict {
        match (message["method"].as_str(), id_of(message)) {
            (Some(_), Some(id)) => {
                let own = id.clone();
                let known = match self.child {
                    0 => own.clone(),
                    child => Value::String(format!("codescout-{child}-{own}")),
                };
                self.server_open.push(Question {
                    known: known.clone(),
                    own,
                });
                if self.child > 0 {
                    message["id"] = known;
                    return Verdict::Changed;
                }
            }
            (Some(CANCELLED), None) => {
                let cancelled = &message["params"]["requestId"];
                let asked = self
                    .server_open
                    .iter()
                    .position(|question| question.own == *cancelled);
                if let Some(at) = asked {
                    let question = self.server_open.remove(at);
                    if question.known != question.own {
                        message["params"]["requestId"] = question.known;
                        return Verdict::Changed;
                    }
                }
            }
            (None, Some(id)) if is_answer(message) => close(&mut self.client_open, id),
            _ => {}
        }
        Verdict::AsItCame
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

    /// Takes the answer to `tookOver`, if the message is it.
    fn is_word_answer(&mut self, message: &Value) -> bool {
        if self.word_asked.is_none()
            || !is_answer(message)
            || id_of(message) != self.word_asked.as_ref()
        {
            return false;
        }
        self.word_asked = None;
        self.word_taken = Some(message.get("result").is_some());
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

/// Removes one open request, if one has this id.
fn close(open: &mut Vec<Value>, id: &Value) {
    if let Some(at) = open.iter().position(|open| open == id) {
        open.remove(at);
    }
}

/// Books each message of one line and gives the line to pass on, if anything of
/// it goes on: the line as it came unless a message of it was changed or taken
/// out. A line that is not JSON goes on as it is.
fn relay(line: Vec<u8>, mut book: impl FnMut(&mut Value) -> Verdict) -> Option<Vec<u8>> {
    let Ok(mut message) = serde_json::from_slice::<Value>(&line) else {
        return Some(line);
    };
    let changed = match &mut message {
        // A batch: each member is a message of its own.
        Value::Array(members) if !members.is_empty() => {
            let mut changed = false;
            members.retain_mut(|member| match book(member) {
                Verdict::AsItCame => true,
                Verdict::Changed => {
                    changed = true;
                    true
                }
                Verdict::Dropped => {
                    changed = true;
                    false
                }
            });
            if members.is_empty() {
                return None;
            }
            changed
        }
        message => match book(message) {
            Verdict::AsItCame => false,
            Verdict::Changed => true,
            Verdict::Dropped => return None,
        },
    };
    Some(if changed {
        message.to_string().into_bytes()
    } else {
        line
    })
}

fn send(to: To, line: Option<Vec<u8>>) -> Vec<Out> {
    line.into_iter().map(|line| Out { to, line }).collect()
}

fn write(to: To, message: &Value) -> Out {
    Out {
        to,
        line: message.to_string().into_bytes(),
    }
}

/// The error that answers the client's request `id`.
fn error(id: &Value, text: &str) -> Out {
    let error = json!({"code": -32000, "message": text});
    write(
        To::Client,
        &json!({"jsonrpc": "2.0", "id": id, "error": error}),
    )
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
                r#"{{"jsonrpc":"2.0","id":{id},"error":{{"code":-32000,"message":"codescout ended during this call; it may have run in part, check before you repeat it"}}}}"#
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

    /// Greets the next child, proves it and changes over to it.
    fn swap(router: &mut Router) {
        prove_next(router);
        router.change_over();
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
    fn a_late_answer_to_a_dead_child_never_reaches_a_new_child_that_uses_the_same_id() {
        let mut router = greeted();
        current(&mut router, &elicit("0"));
        router.current_died();
        assert_eq!(router.in_flight(), 0);
        swap(&mut router);
        let known = r#""codescout-1-0""#;
        assert_eq!(
            current(&mut router, &elicit("0")),
            [out(To::Client, &elicit(known))]
        );
        assert_eq!(client(&mut router, &answer("0")), []);
        assert_eq!(router.in_flight(), 1);
        assert_eq!(
            client(&mut router, &answer(known)),
            [out(To::Current, &answer("0"))]
        );
        assert_eq!(router.in_flight(), 0);
    }

    #[test]
    fn the_answer_comes_back_with_the_child_s_own_id_and_type() {
        let mut router = greeted();
        swap(&mut router);
        let number = r#""codescout-1-3""#;
        let string = r#""codescout-1-\"3\"""#;
        assert_eq!(
            current(&mut router, &elicit("3")),
            [out(To::Client, &elicit(number))]
        );
        assert_eq!(
            current(&mut router, &elicit(r#""3""#)),
            [out(To::Client, &elicit(string))]
        );
        assert_eq!(
            client(&mut router, &answer(string)),
            [out(To::Current, &answer(r#""3""#))]
        );
        let refusal = |id: &str| {
            format!(r#"{{"jsonrpc":"2.0","id":{id},"error":{{"code":-1,"message":"no"}}}}"#)
        };
        assert_eq!(
            client(&mut router, &refusal(number)),
            [out(To::Current, &refusal("3"))]
        );
        assert_eq!(router.in_flight(), 0);
    }

    #[test]
    fn a_cancel_of_a_later_child_names_the_id_that_the_client_knows() {
        let mut router = greeted();
        swap(&mut router);
        current(&mut router, &elicit("0"));
        assert_eq!(
            current(&mut router, &cancel("0")),
            [out(To::Client, &cancel(r#""codescout-1-0""#))]
        );
        assert_eq!(router.in_flight(), 0);
    }

    #[test]
    fn open_questions_of_a_dead_child_are_cancelled() {
        let mut router = greeted();
        client(&mut router, &call("1"));
        current(&mut router, &elicit("0"));
        current(&mut router, &elicit("1"));
        client(&mut router, &answer("1"));
        assert_eq!(
            router.current_died(),
            [out(To::Client, &cancel("0")), died("1")]
        );
        swap(&mut router);
        current(&mut router, &elicit("0"));
        assert_eq!(
            router.current_died(),
            [out(To::Client, &cancel(r#""codescout-1-0""#))]
        );
    }

    #[test]
    fn the_first_child_s_requests_pass_byte_for_byte() {
        let mut router = greeted();
        let request = r#"{ "method":"elicitation/create", "id" : 0,"jsonrpc":"2.0"}"#;
        assert_eq!(current(&mut router, request), [out(To::Client, request)]);
        let reply = r#"{"result" : {}, "id":0 ,"jsonrpc":"2.0"}"#;
        assert_eq!(client(&mut router, reply), [out(To::Current, reply)]);
        current(&mut router, request);
        let cancelled =
            r#"{ "params":{"requestId" :0},"method":"notifications/cancelled","jsonrpc":"2.0"}"#;
        assert_eq!(
            current(&mut router, cancelled),
            [out(To::Client, cancelled)]
        );
    }

    #[test]
    fn each_child_has_ids_of_its_own() {
        let mut router = greeted();
        swap(&mut router);
        swap(&mut router);
        assert_eq!(
            current(&mut router, &elicit("0")),
            [out(To::Client, &elicit(r#""codescout-2-0""#))]
        );
        // The child that is taken back has the ids it had before.
        router.current_died();
        router.take_back();
        assert_eq!(
            current(&mut router, &elicit("5")),
            [out(To::Client, &elicit(r#""codescout-1-5""#))]
        );
        router.current_died();
        swap(&mut router);
        assert_eq!(
            current(&mut router, &elicit("0")),
            [out(To::Client, &elicit(r#""codescout-3-0""#))]
        );
    }

    #[test]
    fn a_stale_answer_inside_a_batch_is_taken_out() {
        let mut router = greeted();
        swap(&mut router);
        current(&mut router, &elicit("0"));
        let batch = format!("[{},{}]", answer("0"), call("1"));
        assert_eq!(
            client(&mut router, &batch),
            [out(To::Current, &format!("[{}]", call("1")))]
        );
        assert_eq!(client(&mut router, &format!("[{}]", answer("0"))), []);
        assert_eq!(
            client(&mut router, &format!("[{}]", answer(r#""codescout-1-0""#))),
            [out(To::Current, &format!("[{}]", answer("0")))]
        );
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
    fn a_yes_of_the_old_child_is_gone_after_the_change_over() {
        let mut router = greeted();
        prove_next(&mut router);
        let id = id_of(&router.ask_ready()[0]);
        current(
            &mut router,
            &format!(r#"{{"jsonrpc":"2.0","id":{id},"result":{{"ready":true,"session":"s"}}}}"#),
        );
        router.change_over();
        assert_eq!(router.take_ready(), None);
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
    fn an_error_answer_to_the_tool_list_is_not_proven() {
        let mut router = greeted();
        let initialize = router.greet_next();
        let followers = next(&mut router, &answer(&id_of(&initialize[0])));
        let list = id_of(&followers[1]);
        next(
            &mut router,
            &format!(r#"{{"jsonrpc":"2.0","id":{list},"error":{{"code":-32603,"message":"no"}}}}"#),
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
    fn the_next_child_gets_the_client_s_own_initialized_line() {
        let said = r#"{"jsonrpc":"2.0","method":"notifications/initialized","params":{"x":1}}"#;
        let mut router = Router::new();
        client(&mut router, INIT);
        current(&mut router, INIT_ANSWER);
        client(&mut router, said);
        let id = id_of(&router.greet_next()[0]);
        assert_eq!(next(&mut router, &answer(&id))[0], out(To::Next, said));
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
        assert_eq!(
            router.current_died(),
            [out(To::Client, &cancel(r#""codescout-1-0""#)), died("1")]
        );
        assert_eq!(router.take_back(), [out(To::Client, TOOLS_CHANGED)]);
        assert_eq!(router.in_flight(), 0);
        assert_eq!(
            client(&mut router, &call("2")),
            [out(To::Current, &call("2"))]
        );
    }

    /// A router whose first server died and whose next one was told so; the request to it.
    fn told() -> (Router, Value) {
        let mut router = greeted();
        router.current_died();
        prove_next(&mut router);
        router.change_over();
        let word = TookOver {
            died_at: 7,
            served_before: false,
            moved: None,
            moved_workspace: None,
        };
        let request = router.tell(&word);
        assert_eq!(request.len(), 1);
        assert_eq!(request[0].to, To::Taking);
        (router, serde_json::from_slice(&request[0].line).unwrap())
    }

    #[test]
    fn a_server_that_takes_over_is_told_with_a_request_of_the_launcher() {
        for (outcome, taken) in [
            (r#""result":{}"#, true),
            (r#""error":{"code":-32601,"message":"no"}"#, false),
        ] {
            let (mut router, request) = told();
            assert_eq!(request["method"], "codescout/tookOver");
            let params = json!({"died_at": 7, "served_before": false});
            assert_eq!(request["params"], params);
            assert_eq!(router.word_taken(), None);
            let line = |id: &Value| bytes(&format!(r#"{{"jsonrpc":"2.0","id":{id},{outcome}}}"#));
            // Neither another answer nor a request of the server is its answer.
            router.from_taking(&line(&json!(1)));
            router.from_taking(&bytes(&elicit(&request["id"].to_string())));
            router.from_taking(b"no json");
            assert_eq!(router.word_taken(), None);
            router.from_taking(&line(&request["id"]));
            assert_eq!(router.word_taken(), Some(taken));
        }
    }

    /// The server serves by then, and the client did not ask.
    #[test]
    fn an_answer_to_the_word_that_comes_late_reaches_nobody() {
        let (mut router, request) = told();
        let late = answer(&request["id"].to_string());
        assert_eq!(current(&mut router, &late), []);
        client(&mut router, &call("1"));
        assert_eq!(
            current(&mut router, &answer("1")),
            [out(To::Client, &answer("1"))]
        );
    }

    #[test]
    fn only_the_tool_calls_of_a_line_are_refused() {
        let mut router = greeted();
        let refused = |id: &str| {
            let error = r#"{"code":-32000,"message":"not now"}"#;
            out(
                To::Client,
                &format!(r#"{{"jsonrpc":"2.0","id":{id},"error":{error}}}"#),
            )
        };
        let ping = r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#;
        let read_res = r#"{"jsonrpc":"2.0","id":5,"method":"resources/read","params":{"uri":"project://summary"}}"#;
        let read_doc = r#"{"jsonrpc":"2.0","id":6,"method":"resources/read","params":{"uri":"doc://progressive-disclosure"}}"#;
        let list_res = r#"{"jsonrpc":"2.0","id":7,"method":"resources/list"}"#;
        let read_no_params = r#"{"jsonrpc":"2.0","id":8,"method":"resources/read"}"#;
        let read_bad_uri =
            r#"{"jsonrpc":"2.0","id":9,"method":"resources/read","params":{"uri":123}}"#;
        let lines = [
            (call("1"), vec![refused("1")]),
            (read_res.to_string(), vec![refused("5")]),
            (read_doc.to_string(), vec![out(To::Current, read_doc)]),
            (list_res.to_string(), vec![refused("7")]),
            (read_no_params.to_string(), vec![refused("8")]),
            (read_bad_uri.to_string(), vec![refused("9")]),
            (ping.to_string(), vec![out(To::Current, ping)]),
            (
                format!("[{},{ping},{}]", call("3"), call("4")),
                vec![
                    refused("3"),
                    refused("4"),
                    out(To::Current, &format!("[{ping}]")),
                ],
            ),
        ];
        for (line, expected) in lines {
            assert_eq!(router.refuse_calls(bytes(&line), "not now"), expected);
        }
        assert_eq!(router.in_flight(), 3, "the two pings and the doc:// read");
    }

    #[test]
    fn the_saved_greeting_tells_the_client_s_name_and_state() {
        let mut router = Router::new();
        assert_eq!(router.client_name(), None);
        assert_eq!(router.greet_next(), []);
        assert!(!router.initialize_answered());
        client(&mut router, INIT);
        assert!(!router.initialize_answered());
        current(&mut router, INIT_ANSWER);
        assert!(router.initialize_answered());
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

    /// Both Codex and Antigravity send `server/discover` before `initialize` (with numeric ids
    /// `0, 1, ...` and `1, 2, ...`). The pre-initialize request must close cleanly on its answer
    /// (including a `-32601` error) and must not be replayed during `greet_next`.
    #[test]
    fn a_request_before_initialize_closes_cleanly_and_is_not_replayed() {
        for (discover_id, init_id, client_info) in [
            (
                0,
                1,
                r#"{"name":"codex-mcp-client","title":"Codex","version":"0.180.0"}"#,
            ),
            (1, 2, r#"{"name":"antigravity-client","version":"v1.0.0"}"#),
        ] {
            let mut router = Router::new();
            let discover =
                format!(r#"{{"jsonrpc":"2.0","id":{discover_id},"method":"server/discover"}}"#);
            let discover_err = format!(
                r#"{{"jsonrpc":"2.0","id":{discover_id},"error":{{"code":-32601,"message":"Method not found"}}}}"#
            );
            let init = format!(
                r#"{{"jsonrpc":"2.0","id":{init_id},"method":"initialize","params":{{"protocolVersion":"2025-06-18","capabilities":{{}},"clientInfo":{client_info}}}}}"#
            );
            let init_ok = format!(r#"{{"jsonrpc":"2.0","id":{init_id},"result":{{}}}}"#);

            assert_eq!(
                client(&mut router, &discover),
                [out(To::Current, &discover)]
            );
            assert_eq!(router.in_flight(), 1);
            assert!(!router.initialize_answered());
            assert_eq!(router.greet_next(), []);

            assert_eq!(
                current(&mut router, &discover_err),
                [out(To::Client, &discover_err)]
            );
            assert_eq!(router.in_flight(), 0);
            assert!(!router.initialize_answered());

            assert_eq!(client(&mut router, &init), [out(To::Current, &init)]);
            assert_eq!(router.in_flight(), 1);
            assert!(!router.initialize_answered());

            assert_eq!(current(&mut router, &init_ok), [out(To::Client, &init_ok)]);
            assert_eq!(router.in_flight(), 0);
            assert!(router.initialize_answered());

            client(&mut router, SAID_INITIALIZED);
            assert!(router.initialized());

            let expected_name: Value = serde_json::from_str(client_info).unwrap();
            assert_eq!(router.client_name(), expected_name["name"].as_str());

            let replayed = router.greet_next();
            assert_eq!(replayed.len(), 1);
            let msg: Value = serde_json::from_slice(&replayed[0].line).unwrap();
            assert_eq!(msg["method"], "initialize");
            assert_eq!(msg["params"]["clientInfo"], expected_name);

            let followers = next(&mut router, &answer(&id_of(&replayed[0])));
            let list = id_of(&followers[1]);
            next(
                &mut router,
                &format!(
                    r#"{{"jsonrpc":"2.0","id":{list},"result":{{"tools":[{{"name":"grep"}}]}}}}"#
                ),
            );
            assert!(router.next_is_proven());
        }
    }
}
