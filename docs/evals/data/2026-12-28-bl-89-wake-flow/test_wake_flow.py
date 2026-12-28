"""python3 -m pytest docs/evals/data/2026-12-28-bl-89-wake-flow"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import wake_flow as w

A, B = "@bg_0000000a", "@bg_0000000b"


def at(second):  # of one hour
    return f"2026-12-22T10:{second // 60:02d}:{second % 60:02d}.000Z"


def call(second, tid, command="", name=w.RUN, **more):
    block = {"type": "tool_use", "id": tid, "name": name, "input": {"command": command, **more}}
    return {"type": "assistant", "timestamp": at(second), "message": {"content": [block]}}


def start(second, tid, handle, answered=None):
    answer = {"type": "tool_result", "tool_use_id": tid, "content": f'{{"output_id": "{handle}"}}'}
    return [call(second, tid, "x", run_in_background=True),
            {"type": "user", "timestamp": at(second if answered is None else answered), "message": {"content": [answer]}}]


def wake(second, handle, what="ended: exited 0", mid_turn=False):
    said = f"Stop hook feedback:\ncodescout background job {handle} {what}"
    if mid_turn:
        return {"type": "attachment", "timestamp": at(second), "attachment": {"type": "queued_command", "prompt": said}}
    return {"type": "user", "timestamp": at(second), "message": {"content": said}}


def jobs(records, all_wakes=True):
    return w.jobs_of(w.events_of(records)[0], all_wakes)


def test_a_wake_with_nothing_before_it_is_clean():
    (job,) = jobs([*start(0, "1", A), wake(60, A), call(61, "2", f"tail -5 {A}")], all_wakes=False)
    assert w.clean(job) and job["first"] is None


def test_a_read_before_the_wake_is_counted_with_its_distance():
    (job,) = jobs([*start(0, "1", A), call(5, "2", "ls"), call(9, "3", f"tail {A}"), wake(60, A)])
    assert job["first"] == (2, 9) and w.early(job) and not w.clean(job)


def test_the_third_call_is_an_early_read_and_the_fourth_is_not():
    calls = [call(n, str(n), "ls") for n in (2, 3, 4)]
    read = call(5, "5", f"tail {A}")
    (third,), (fourth,) = (jobs([*start(0, "1", A), *before, read, call(6, "6", f"tail {A}"), wake(60, A)]) for before in (calls[:2], calls))
    assert third["first"] == (3, 5) and w.early(third)
    assert fourth["first"][0] == 4 and not w.early(fourth)


def test_a_mid_turn_wake_does_not_lengthen_the_gap_in_the_original_measure():
    records = [*start(0, "1", A), *start(1, "2", B), wake(2, B, mid_turn=True), call(3, "3", f"tail {A}")]
    assert [jobs(records, all_wakes=x)[0]["first"][0] for x in (False, True)] == [2, 3]


def test_a_mid_turn_wake_counts_from_where_it_was_shown_not_from_when_it_was_queued():
    (job,) = jobs([*start(0, "1", A), call(20, "2", f"tail {A}"), wake(10, A, mid_turn=True)])
    assert job["reads"] == 1 and not w.clean(job)


def test_still_running_is_a_wake_and_is_told_apart():
    records = [*start(0, "1", A), wake(1800, A, "is still running after 30 min"), call(1801, "2", f"tail -1 {A}"), wake(2000, A)]
    (job,) = jobs(records, all_wakes=False)
    assert w.clean(job) and job["running"]
    assert not jobs([*start(0, "1", A), wake(5, A)])[0]["running"]


def test_a_job_with_no_wake_is_not_clean():
    assert not w.clean(*jobs(start(0, "1", A)))


def test_monitor_and_scheduled_wakes_are_waits():
    for name in ("Monitor", "ScheduleWakeup"):
        (job,) = jobs([*start(0, "1", A), call(3, "3", name=name), wake(9, A)])
        assert not w.clean(job) and not w.clean_but_for_short_sleeps(job)


def test_a_wake_between_two_calls_counts_only_with_all_wakes():
    records = [*start(0, "1", A), wake(30, A, mid_turn=True), call(31, "2", f"tail {A}")]
    assert w.clean(*jobs(records)) and jobs(records)[0]["woke"] == "mid-turn"
    (job,) = jobs(records, all_wakes=False)
    assert job["woke"] is None and w.early(job)


def test_a_wake_written_before_the_answer_of_its_start():
    records = [*start(0, "1", A, answered=9), wake(5, A, mid_turn=True)]
    assert jobs(records)[0]["woke"] == "mid-turn" and jobs(records, all_wakes=False)[0]["woke"] is None


def test_an_old_wake_does_not_end_a_new_job_with_the_same_handle():
    records = [*start(0, "1", A), wake(5, A), wake(6, A), *start(10, "2", A)]
    assert [bool(j["woke"]) for j in jobs(records)] == [True, False]


def test_a_handle_that_comes_back_is_a_second_job():
    assert len(jobs([*start(0, "1", A), *start(50, "2", A), wake(60, A)])) == 2


def test_a_sleep_touches_every_open_job_and_a_short_one_is_told_apart():
    one, two = jobs([*start(0, "1", A), *start(1, "2", B), wake(2, B), call(3, "3", "kill 1; sleep 1"), wake(9, A)])
    assert not w.clean(one) and w.clean_but_for_short_sleeps(one) and w.clean(two)
    (job,) = jobs([*start(0, "1", A), call(3, "3", "sleep 2m; cat log"), wake(300, A)])
    assert not w.clean_but_for_short_sleeps(job)
    for command in ("until test -f x; do sleep 5; done", "sleep 10", "sleep 30; ls; sleep 1", "tail --pid=9 -f x"):
        (job,) = jobs([*start(0, "1", A), call(3, "3", command), wake(300, A)])
        assert not w.clean_but_for_short_sleeps(job), command


def test_a_start_that_a_resumed_session_repeats_counts_once():
    assert len(jobs(start(0, "1", A) + start(0, "1", A))) == 1


def test_a_start_without_a_handle_is_not_paired():
    events, unpaired = w.events_of([call(0, "1", "x", run_in_background=True)])
    assert not events and len(unpaired) == 1


def test_a_range_holds_whole_days_in_bucharest():
    start_, end = w.days("2026-12-14..2026-12-19")
    assert start_.isoformat() == "2026-12-14T00:00:00+02:00" and end.isoformat() == "2026-12-20T00:00:00+02:00"
