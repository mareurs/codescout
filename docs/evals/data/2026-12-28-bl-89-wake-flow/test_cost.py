"""python3 -m pytest docs/evals/data/2026-12-28-bl-89-wake-flow"""
import cost
import wake_flow as w
from test_wake_flow import A, call, start, wake


def test_only_calls_before_the_wake_that_name_the_job_or_wait_are_polls():
    records = [call(0, "0", "sleep 60"), *start(1, "1", A), call(2, "2", "ls"), call(3, "3", f"sleep 30; tail {A}"),
               wake(60, A), call(61, "4", f"tail {A}"), call(62, "5", "sleep 60")]
    assert cost.polls_of(w.events_of(records)[0]) == {"3": 30}


def test_the_lines_of_one_answer_are_one_request():
    lines = [call(0, "1", "ls"), call(1, "2", "ls")]
    for line in lines:
        line["message"].update(id="m", model="x", usage={"output_tokens": 5})
    (request,) = cost.requests_of(lines).values()
    assert request["tools"] == {"1", "2"} and request["usage"]["output_tokens"] == 5
