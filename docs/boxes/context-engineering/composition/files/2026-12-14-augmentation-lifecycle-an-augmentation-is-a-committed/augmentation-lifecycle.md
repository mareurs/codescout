## Augmentation Lifecycle
<!-- serves: doc.augment -->

An augmentation attaches a persistent prompt to an artifact. It is the sidecar file the
document declares with `expects_augmentation:`, and `doc(action="augment")` is refused with the
line that names that file: write it yourself and commit it: codescout reads the committed sidecar only, so `get` and `update`
do not see an uncommitted one.

