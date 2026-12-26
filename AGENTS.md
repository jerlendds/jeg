# Working on Jeg

Jeg is a patch-based distribution of Zed. This repository owns the upstream pin, build scripts, source overlay, and downstream patches—not Zed’s source tree or Git history.

## Where changes belong

- `upstream/stable.json` pins the upstream release tag and its exact commit. Update both together. `get-repo.sh` verifies the tag through GitHub’s API and shallow-fetches the commit into the ignored `zed/` checkout. Never merge upstream history into this repository.
- Put new downstream source in `overlay/` and changes to existing upstream files in `patches/`. Keep each patch focused. `prepare-zed.sh` copies the overlay first, then applies common patches and the selected `patches/<platform>/` stack, each in filename order.
- Treat `zed/` as generated. Edit it when repairing a patch, then save the change to the patch stack. Don’t overwrite a dirty checkout or an active repair to start a new build.

## Editing and repairing patches

1. To find conflicts after changing the pin, run `./dev/build.sh`. To edit a specific patch, run `./dev/patch.sh <name.patch>` (or `./dev/patch.sh <platform>/<name.patch>`).
2. Edit the files in `zed/`, resolve and remove any `.rej` files, and keep only edits that belong to the current patch. Use `./dev/build.sh --prepared` to compile that working state without replaying the stack.
3. Run `./dev/update_patches.sh` to regenerate the current patch against its own baseline and replay the rest. If the next patch fails, repeat the repair for that patch.

## Validation

- Always build the Android app with `./mobile/apk.sh` and update `mobile/target/jeg.apk`. Do not create alternate `jeg-*.apk` builds.

- For shell changes, run `bash -n` on the modified scripts and `git diff --check`.
- For pin, overlay, or patch changes, run `./dev/build.sh --strict` to verify a fresh replay and compile the editor. Strict mode must stop on a failed patch without leaving rejected hunks. For a replay without compilation, run `./get-repo.sh` then `./prepare-zed.sh`.
- `JEG_PLATFORM=linux`, `macos`, or `windows` selects a patch stack for inspection; it does not cross-compile. Report patch replay, native builds, and runtime tests separately.

## Downstream behavior

- Keep Jeg’s user data separate from Zed’s. The internal Cargo binary is still named `zed` for compatibility with upstream build scripts.
- Keep client-side usage metrics and diagnostic uploads disabled. Editor updates must use Jeg’s release page or the configured `JEG_UPDATE_FEED`, never the upstream editor feed. Zed’s remote-server download endpoint is separate.

See [README.md](README.md) for prerequisites, release build commands, and the update-feed contract.
