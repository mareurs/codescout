`doc(action="delete", id=…)` needs a checkout that has opted in and names a document of it by its
key. When the file is already gone it answers that nothing is left to delete. Prefer `move`: a
delete of a file git never held destroys its only copy.

