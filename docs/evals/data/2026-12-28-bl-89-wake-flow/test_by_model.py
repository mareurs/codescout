"""python3 -m pytest docs/evals/data/2026-12-28-bl-89-wake-flow"""
import by_model as m
import wake_flow as w
from test_wake_flow import A, B, call, start, wake

RUNNING = "is still running after 30 min"


def walk(*records):
    return m.walk(w.events_of(records)[0])


def test_a_call_that_names_the_job_or_waits_long_is_a_poll():
    for command, polls in ((f"tail {A}", 1), (f"tail {B}", 0), ("sleep 10; cat log", 1), ("sleep 9; cat log", 0),
                           ("until test -f x; do sleep 5; done", 1), ("tail --pid=3 -f x", 1), ("ls", 0)):
        (job,) = walk(*start(0, "1", A), call(2, "2", command), wake(60, A))
        assert (job["polls"], job["calls"]) == (polls, 1), command
        assert job["waits"] == (polls if A not in command else 0), command


def test_calls_after_the_end_wake_belong_to_no_job():
    (job,) = walk(*start(0, "1", A), wake(5, A, mid_turn=True), call(6, "2", f"tail {A}"))
    assert job["polls"] == 0 and not job["segments"] and m.ended(job)


def test_after_still_running_reads_and_waits_go_to_that_wake():
    (job,) = walk(*start(0, "1", A), wake(100, A, RUNNING), call(101, "2", f"tail {A}"), call(102, "3", f"sleep 60; tail {A}"),
                  wake(200, A, RUNNING), call(201, "4", f"tail {A}"), wake(300, A), call(301, "5", f"tail {A}"))
    assert job["polls"] == 0 and job["segments"] == [{"reads": 2, "waits": 1}, {"reads": 1, "waits": 0}] and m.ended(job)


def test_a_wake_written_before_the_answer_of_its_start():
    (job,) = walk(wake(5, A, mid_turn=True), *start(0, "1", A, answered=9))
    assert m.ended(job)
    old, new = walk(*start(0, "1", A), wake(5, A), wake(6, A), *start(10, "2", A))
    assert m.ended(old) and not new["wakes"]


def test_a_reused_handle_is_a_new_job():
    old, new = walk(*start(0, "1", A), *start(50, "2", A), call(51, "3", f"tail {A}"), wake(60, A))
    assert (old["polls"], new["polls"]) == (0, 1) and not old["wakes"]


def test_the_difference_is_5_6_minus_5_5():
    jobs = [{"session": s, "family": f, "polls": p} for s in range(6) for f, p in (("5.5", 0), ("5.6", 1), ("other", 1))]
    assert m.difference(jobs).startswith("+100 points")
    assert m.difference(jobs[:1]) == "one side is empty"


def test_the_family_is_read_from_the_model_name():
    assert [m.family(x) for x in ("claude-opus-5-6", "claude-sonnet-5-5", "claude-fable-5-2", None)] == ["5.6", "5.5", "other", "other"]
