import hashlib
import importlib.util
import json
import os
from pathlib import Path
import sys
import unittest
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/"bundled"))
import test_native_provenance_policy as policy_fixture
from codex_history import read_codex_history
from native_provenance_history import apply_checkpoint
from test_native_provenance_fence import FenceProofTests as _FenceFixture
del _FenceFixture

@unittest.skipUnless(sys.platform=="linux","native lease proof is Linux-only")
class HistoryCheckpointTests(unittest.TestCase):
    def setUp(self):
        import test_native_provenance_fence as fences
        self.fence=fences.FenceProofTests()
        self.fence.setUp()
        self.addCleanup(self.fence.doCleanups)
        self.root=self.fence.root
        self.env=dict(self.fence.env,CODEX_SESSION_ID="root",CODEX_THREAD_ID="root")
        self.fixture=policy_fixture.ExecutionPolicyTests()
        self.fixture.setUp()
        self.rows=self.fixture.rows
        self.rows[0][1]["payload"]["cwd"]=str(self.root)
        self.history=self.root/"rollout.jsonl"
        self.history.write_text("".join(json.dumps(row)+"\n" for _,row in self.rows))
        self.events=self.fixture.events
        for _,data in self.events:
            if "cwd" in data: data["cwd"]=str(self.root)
        self.write_journal()
    def write_journal(self):
        prefix=self.history.read_bytes()
        identity=dict(schema=1,root="root",thread="root",epoch="epoch",history=str(self.history),
            history_bytes=len(prefix),history_sha256=hashlib.sha256(prefix).hexdigest())
        self.events[0]=("header",identity)
        path=Path(str(self.history)+".provenance-epoch.journal")
        lines=[]; previous="0"*64
        for seq,(kind,data) in enumerate(self.events):
            body=json.dumps(dict(seq=seq,previous=previous,kind=kind,data=data))
            previous=hashlib.sha256(body.encode()).hexdigest()
            lines.append(json.dumps(dict(body=body,sha256=previous)))
        path.write_text("\n".join(lines)+"\n")
        checkpoint=dict(identity=identity,path=str(path),seq=len(lines)-1,sha256=previous,call_id="formatter")
        cert=json.loads(self.env["CODESCOUT_NATIVE_PROVENANCE"])
        cert["checkpoint"]=checkpoint
        self.env["CODESCOUT_NATIVE_PROVENANCE"]=json.dumps(cert)
    def apply(self):
        return apply_checkpoint(self.history,read_codex_history(self.history),self.env,self.root)
    def test_actual_checkpoint_removes_only_bound_wrapper_gap_and_recovers_inner_write(self):
        import fcntl
        baseline=read_codex_history(self.history)
        self.assertEqual(len(baseline.gaps),1)
        fcntl.flock(self.fence.fd,fcntl.LOCK_EX|fcntl.LOCK_NB)
        batch=self.apply()
        self.assertEqual(batch.gaps,[])
        self.assertEqual([(op.name,op.input,op.principal) for op in batch.operations],
            [("mcp__codescout__create_file",{"path":"a.rs"},"codex:root")])
    def test_missing_live_fence_cannot_clear_the_wrapper(self):
        batch=self.apply()
        self.assertTrue(any("wrapper" in gap.reason for gap in batch.gaps))
        self.assertTrue(any("checkpoint" in gap.reason for gap in batch.gaps))
        self.assertEqual(batch.operations,[])
    def test_unrelated_syntax_gap_is_preserved(self):
        import fcntl
        with self.history.open("a") as stream: stream.write("bad json\n")
        fcntl.flock(self.fence.fd,fcntl.LOCK_EX|fcntl.LOCK_NB)
        batch=self.apply()
        self.assertTrue(any("malformed" in gap.reason for gap in batch.gaps))
    def test_unrelated_reason_on_the_same_certified_wrapper_locator_is_preserved(self):
        import fcntl
        from provenance_records import CoverageGap, HistoryBatch
        baseline=read_codex_history(self.history)
        unrelated=CoverageGap(f"{self.history}:2","conflicting native replay at wrapper locator",self.root)
        batch=HistoryBatch(baseline.operations,baseline.gaps+[unrelated])
        fcntl.flock(self.fence.fd,fcntl.LOCK_EX|fcntl.LOCK_NB)
        result=apply_checkpoint(self.history,batch,self.env,self.root)
        self.assertEqual(result.gaps,[unrelated])
        self.assertEqual(len(result.operations),1)

    def test_unknown_shell_write_keeps_opaque_history(self):
        import fcntl
        self.events[7][1].update(tool="run_command",arguments={"command":"bash unknown.sh"})
        self.write_journal()
        fcntl.flock(self.fence.fd,fcntl.LOCK_EX|fcntl.LOCK_NB)
        self.assertTrue(self.apply().gaps)

    def prepare_completed_formatter(self, metadata, command="./bundled/fmt-mine.sh", exit_code=0):
        call = "previous-formatter"
        formatter_args = {"command": command}
        payload = {"exit_code": exit_code, "stdout": "fmt-mine: formatted 1 file"}
        if metadata is None:
            payload["_meta"] = {"codescout/verifiedFormatter": {
                "version": 1, "call_id": call, "root": str(self.root),
            }}
        result = {"isError": False, "content": [{"type": "text", "text": json.dumps(payload)}]}
        if metadata is not None:
            result["_meta"] = {"codescout/verifiedFormatter": metadata}
        self.events[10][1]["sequence"] = 3
        self.events[10:10] = [
            ("cell_callback", {"cell_id": "cell", "runtime_id": "previous", "sequence": 2}),
            ("received", {"call_id": call, "scope": "operation", "tool": "mcp__alias__run_command",
                          "arguments": formatter_args, "arguments_complete": True, "cwd": str(self.root),
                          "source": {"kind": "code_mode", "cell_id": "cell", "runtime_id": "previous"}}),
            ("dispatch", {"call_id": call}),
            ("mcp_dispatch", {"call_id": call, "server": "alias", "tool": "run_command",
                              "arguments": formatter_args, "fence_capability": True}),
            ("mcp_outcome", {"call_id": call, "result": result}),
            ("outcome", {"call_id": call, "outcome": "completed"}),
        ]
        self.write_journal()

    def test_completed_verified_formatter_preserves_prior_ownership(self):
        import fcntl
        self.prepare_completed_formatter({
            "version": 1, "call_id": "previous-formatter", "root": str(self.root),
        })
        fcntl.flock(self.fence.fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        batch = self.apply()
        self.assertEqual(batch.gaps, [])
        self.assertEqual([(op.input, op.principal) for op in batch.operations],
                         [({"path": "a.rs"}, "codex:root")])

    def test_earlier_shell_requires_matching_server_metadata_and_success(self):
        from copy import deepcopy
        import fcntl
        receipt = {"version": 1, "call_id": "previous-formatter", "root": str(self.root)}
        exact = "./bundled/fmt-mine.sh"
        events = deepcopy(self.events)
        fcntl.flock(self.fence.fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        for metadata, command, exit_code in (
            (None, exact, 0),
            (dict(receipt, call_id="another-call"), exact, 0),
            (dict(receipt, root=str(self.root / "other")), exact, 0),
            (dict(receipt, version=True), exact, 0),
            (receipt, "bash unknown.sh", 0),
            (receipt, exact, 1),
        ):
            with self.subTest(metadata=metadata, command=command, exit_code=exit_code):
                self.events = deepcopy(events)
                self.prepare_completed_formatter(metadata, command, exit_code)
                batch = self.apply()
                self.assertEqual(batch.operations, [])
                self.assertTrue(any("prior shell effects" in gap.reason for gap in batch.gaps))

    def test_failed_buffer_lookup_requires_server_proof_of_no_shell_spawn(self):
        import fcntl
        fcntl.flock(self.fence.fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        self.prepare_completed_formatter(None, command="tail -1 @cmd_ffffffff")
        prior = next(data for kind, data in self.events
                     if kind == "mcp_outcome" and data["call_id"] == "previous-formatter")
        result = {
            "isError": False,
            "content": [{"type": "text", "text": json.dumps({
                "ok": False,
                "error": "buffer reference not found: @cmd_ffffffff",
                "_meta": {"codescout/noShellSpawn": {"version": 1}},
            })}],
        }
        prior["result"] = result
        cases = [(None, False), ({"version": True}, False), ({"version": 2}, False),
                 ({"version": 1}, True)]
        for metadata, accepted in cases:
            with self.subTest(metadata=metadata):
                if metadata is not None:
                    result["_meta"] = {"codescout/noShellSpawn": metadata}
                self.write_journal()
                batch = self.apply()
                if accepted:
                    self.assertEqual(batch.gaps, [])
                    self.assertEqual([op.source_id for op in batch.operations], ["codex:root/root/writer"])
                else:
                    self.assertTrue(any("prior shell effects" in gap.reason for gap in batch.gaps))

    def test_atomic_refusal_is_preserved_as_no_write(self):
        import fcntl
        self.events[8][1]["result"]={"content":[{"type":"text","text":'{"ok":false}'}],"isError":False}
        self.write_journal()
        fcntl.flock(self.fence.fd,fcntl.LOCK_EX|fcntl.LOCK_NB)
        self.assertEqual(self.apply().operations[0].outcome,"no-write-refused")
    def test_foreign_history_does_not_borrow_current_checkpoint(self):
        foreign=self.root/"foreign.jsonl"
        foreign.write_bytes(self.history.read_bytes())
        batch=read_codex_history(foreign)
        self.assertEqual(apply_checkpoint(foreign,batch,self.env,self.root),batch)

    def prepare_cold_resume(self, seal=True):
        previous_history = self.history.read_bytes()
        identity = dict(
            schema=1, root="root", thread="root", epoch="prior", history=str(self.history),
            history_bytes=len(previous_history), history_sha256=hashlib.sha256(previous_history).hexdigest(),
        )
        events = [
            ("header", identity),
            *self.events[1:10],
            ("cell_closed", {"cell_id": "cell", "final_sequence": 1}),
            ("outcome", {"call_id": "wrapper", "outcome": "completed"}),
        ]
        if seal:
            events.append(("epoch_closed", {}))
        previous = "0" * 64
        lines = []
        for seq, (kind, data) in enumerate(events):
            body = json.dumps(dict(seq=seq, previous=previous, kind=kind, data=data))
            previous = hashlib.sha256(body.encode()).hexdigest()
            lines.append(json.dumps(dict(body=body, sha256=previous)))
        prior = Path(str(self.history) + ".provenance-prior.journal")
        prior.write_text("\n".join(lines) + "\n")
        # The verifier refuses a prior journal that is group or world writable. write_text honours the
        # umask, so under 0002 (the Ubuntu default) the fixture would be refused for its mode, not for
        # the property each test names: say the mode.
        prior.chmod(0o600)
        digest = hashlib.sha256(prior.read_bytes()).hexdigest()

        with self.history.open("a") as stream:
            stream.write(json.dumps({"type": "response_item", "payload": {
                "type": "function_call", "name": "exec", "call_id": "resumed-wrapper", "arguments": "{}",
            }}) + "\n")
        self.events = [
            self.events[0],
            ("prior_epochs", {"journals": {"prior": digest}}),
            *((kind, dict(data, call_id="resumed-wrapper")) for kind, data in self.events[1:4]),
            ("cell_callback", dict(self.events[10][1], sequence=1)),
            *self.events[11:],
        ]
        self.write_journal()
        return prior

    def test_cold_resume_recovers_the_same_cell_id_in_two_verified_epochs(self):
        import fcntl
        self.prepare_cold_resume()
        fcntl.flock(self.fence.fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        self.assertEqual(len(read_codex_history(self.history).gaps), 2)
        batch = self.apply()
        self.assertEqual(batch.gaps, [])
        self.assertEqual([(op.input, op.principal) for op in batch.operations],
                         [({"path": "a.rs"}, "codex:root")])

    def test_cold_resume_does_not_use_an_unsealed_epoch(self):
        import fcntl
        self.prepare_cold_resume(seal=False)
        fcntl.flock(self.fence.fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        batch = self.apply()
        self.assertEqual(batch.operations, [])
        self.assertEqual(sum("opaque Codex" in gap.reason or "orchestration wrapper" in gap.reason
                             for gap in batch.gaps), 2)
        self.assertTrue(any("prior journal is not sealed" in gap.reason for gap in batch.gaps))

    def test_cold_resume_checks_the_bound_digest_before_using_prior_events(self):
        import fcntl
        prior = self.prepare_cold_resume()
        with prior.open("ab") as stream:
            stream.write(b"\n")
        fcntl.flock(self.fence.fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        batch = self.apply()
        self.assertEqual(batch.operations, [])
        self.assertTrue(any("prior journal digest differs" in gap.reason for gap in batch.gaps))

    def test_cold_resume_refuses_an_aliased_prior_epoch(self):
        import fcntl
        prior = self.prepare_cold_resume()
        os.link(prior, self.root / "unexpected-alias")
        fcntl.flock(self.fence.fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        batch = self.apply()
        self.assertEqual(batch.operations, [])
        self.assertTrue(any("prior journal permissions or linkage differ" in gap.reason for gap in batch.gaps))

    def test_real_scanner_consumes_live_proof_but_does_not_cache_clearance(self):
        import fcntl
        script=Path(__file__).resolve().parents[1]/"bundled/file-provenance.py"
        spec=importlib.util.spec_from_file_location("native_scanner_test",script)
        scanner=importlib.util.module_from_spec(spec)
        spec.loader.exec_module(scanner)
        env=dict(self.env,HOME=str(self.root),
            FILE_PROVENANCE_CODEX_ROOTS_JSON=json.dumps([str(self.history)]),
            FILE_PROVENANCE_ROOTS=str(self.root/"absent-claude"),
            FILE_PROVENANCE_CACHE_DIR=str(self.root/"history-cache"))
        fcntl.flock(self.fence.fd,fcntl.LOCK_EX|fcntl.LOCK_NB)
        result=scanner.scan_provenance(self.root,env)
        self.assertEqual(result.owners,{"a.rs":[("codex:root",None)]})
        self.assertEqual(result.gaps,[])
        fcntl.flock(self.fence.fd,fcntl.LOCK_UN)
        second=scanner.scan_provenance(self.root,env)
        self.assertEqual(second.owners,{})
        self.assertTrue(second.gaps)
    def test_real_formatter_writes_only_while_the_certified_lease_is_live(self):
        import fcntl
        import shutil
        import subprocess
        bundled=Path(__file__).resolve().parents[1]/"bundled"
        shutil.copytree(bundled,self.root/"bundled",ignore=shutil.ignore_patterns("__pycache__"))
        (self.root/"Cargo.toml").write_text('[package]\nname="native-proof-fixture"\nversion="0.1.0"\nedition="2021"\n[lib]\npath="a.rs"\n')
        path=self.root/"a.rs"
        path.write_text("pub fn sample() {}\n")
        subprocess.run(["git","init","-q",str(self.root)],check=True)
        subprocess.run(["git","-C",str(self.root),"add","Cargo.toml","a.rs"],check=True)
        subprocess.run(["git","-C",str(self.root),"-c","user.name=Fixture","-c","user.email=x@example.invalid",
                        "commit","-qm","base"],check=True)
        raw="pub fn sample(){println!(\"own\");}\n"
        path.write_text(raw)
        env=dict(os.environ)
        for key in ("CLAUDE_CODE_SESSION_ID","CLAUDE_CONFIG_DIR","CODESCOUT_CONTEXT_FILE"):
            env.pop(key,None)
        env.update(self.env,HOME=str(self.root),
        RUSTUP_HOME=os.environ.get("RUSTUP_HOME",str(Path.home()/".rustup")),
        FILE_PROVENANCE_ROOTS=str(self.root/"absent-claude"),
            FILE_PROVENANCE_CODEX_ROOTS_JSON=json.dumps([str(self.history)]),
            FILE_PROVENANCE_CACHE_DIR="")
        command=["bash","bundled/fmt-mine.sh"]
        refused=subprocess.run(command,cwd=self.root,env=env,pass_fds=(self.fence.fd,self.fence.coordination_fd),capture_output=True,text=True)
        self.assertNotEqual(refused.returncode,0)
        self.assertEqual(path.read_text(),raw)
        fcntl.flock(self.fence.fd,fcntl.LOCK_EX|fcntl.LOCK_NB)
        allowed=subprocess.run(command,cwd=self.root,env=env,pass_fds=(self.fence.fd,self.fence.coordination_fd),capture_output=True,text=True)
        self.assertEqual(allowed.returncode,0,allowed.stdout+allowed.stderr)
        self.assertEqual(path.read_text(),'pub fn sample() {\n    println!("own");\n}\n')

if __name__=="__main__": unittest.main()
