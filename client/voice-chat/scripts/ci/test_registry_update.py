import hashlib
import json
import tempfile
import tomllib
import unittest
from pathlib import Path

import registry_update


SHA = "a" * 40


def release(version, created_at, *, prerelease=True, draft=False, marked=True):
    body = f"""<!-- voice-chat:nightly-sdk -->
- Horizon release: [Nightly 2026-11-22 · f1bb66f](https://github.com/horizon-rust/horizon/releases/tag/nightly)
- Horizon commit: `{SHA}`
"""
    if not marked:
        body = ""
    return {
        "tag_name": f"v{version}",
        "created_at": created_at,
        "html_url": f"https://github.com/JKearnsl/voice-chat/releases/tag/v{version}",
        "prerelease": prerelease,
        "draft": draft,
        "body": body,
    }


def entry(*versions):
    blocks = []
    for version, published in versions:
        blocks.append(
            f'''[[versions]]
version = "{version}"
published = "{published}"
game = "26.3"
file = "voice_chat-{version}.hmod"
sha256 = "{"0" * 64}"
'''
        )
    return 'id = "voice_chat"\nkind = "native-mod"\n\n' + "\n".join(blocks)


class ReleasePlanTests(unittest.TestCase):
    def test_selects_three_newest_unpublished_nightly_releases(self):
        releases = [
            release("1.0.6", "2026-11-24T01:00:00Z"),
            release("1.0.5", "2026-11-23T01:00:00Z"),
            release("1.0.4", "2026-11-22T01:00:00Z"),
            release("1.0.3", "2026-11-21T01:00:00Z"),
        ]

        planned = registry_update.plan_versions(entry(), releases)

        self.assertEqual([item["version"] for item in planned], ["1.0.6", "1.0.5", "1.0.4"])
        self.assertEqual(planned[0]["asset"], "voice_chat-1.0.6.hmod")
        self.assertEqual(
            planned[0]["asset_url"],
            "https://github.com/JKearnsl/voice-chat/releases/download/v1.0.6/voice_chat-1.0.6.hmod",
        )
        self.assertEqual(planned[0]["horizon_sha"], SHA)
        self.assertEqual(planned[0]["published"], "2026-11-24")

    def test_ignores_existing_manual_draft_and_unmarked_releases(self):
        releases = [
            release("1.0.6", "2026-11-24T01:00:00Z", marked=False),
            release("1.0.5", "2026-11-23T01:00:00Z", draft=True),
            release("1.0.4", "2026-11-22T01:00:00Z", prerelease=False),
            release("1.0.3", "2026-11-21T01:00:00Z"),
            release("1.0.2", "2026-11-20T01:00:00Z"),
        ]
        existing = entry(("1.0.3", "2026-11-21"))

        planned = registry_update.plan_versions(existing, releases)

        self.assertEqual([item["version"] for item in planned], ["1.0.2"])


class EntryUpdateTests(unittest.TestCase):
    def test_inserts_versions_by_date_and_puts_new_same_day_versions_first(self):
        candidates = [
            registry_update.nightly_release(release("1.0.5", "2026-11-23T01:00:00Z")),
            registry_update.nightly_release(release("1.0.4", "2026-11-22T01:00:00Z")),
        ]
        additions = [
            (candidate["published"], registry_update.version_block(candidate, "a" * 64))
            for candidate in candidates
        ]
        original = entry(
            ("1.0.3", "2026-11-23"),
            ("1.0.2", "2026-11-21"),
        )

        updated = registry_update.insert_version_blocks(original, additions)
        parsed = tomllib.loads(updated)

        self.assertEqual(parsed["id"], "voice_chat")
        self.assertEqual(
            [version["version"] for version in parsed["versions"]],
            ["1.0.5", "1.0.3", "1.0.4", "1.0.2"],
        )

    def test_hashes_downloaded_artifacts_and_writes_pull_request_body(self):
        candidate = registry_update.nightly_release(release("1.0.4", "2026-11-22T01:00:00Z"))
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            entry_path = root / "voice_chat.toml"
            plan_path = root / "plan.json"
            body_path = root / "body.md"
            artifact = root / "downloads" / "1.0.4" / candidate["asset"]
            artifact.parent.mkdir(parents=True)
            artifact.write_bytes(b"voice chat package")
            entry_path.write_text(entry(), encoding="utf-8")
            plan_path.write_text(json.dumps([candidate]), encoding="utf-8")

            registry_update.update_entry(entry_path, plan_path, root / "downloads", body_path)

            sha256 = hashlib.sha256(b"voice chat package").hexdigest()
            parsed = tomllib.loads(entry_path.read_text(encoding="utf-8"))
            self.assertEqual(parsed["versions"][0]["sha256"], sha256)
            body = body_path.read_text(encoding="utf-8")
            self.assertEqual(
                body,
                f"""**Project:** `voice_chat` — update

**File:**

{candidate['asset_url']}

- [x] I made it, or I am allowed to publish it, under the licence the entry names.
- [x] If it ports or translates another mod, the original's licence allows it (or its authors agreed), and my page
      credits and links the original.
- [x] It has no code, assets or data from Minecraft, Mojang or Microsoft, and nothing that harms players.
- [x] I read and accept the [mod policy](https://github.com/horizon-rust/horizon-mods/blob/main/MOD-POLICY.md): I am this
      project's author or publisher and responsible for it; the Horizon project is not.
- [x] The `source` link has the code this file was built from.
- [x] I ran `cargo horizon-mod check <file>` and it passed.

The `stage` check puts each linked file in the `staging` release as `<sha256>.<extension>` and re-runs the check. A file
linked anywhere else: ask a reviewer to stage it.

Reviewers follow [REVIEWING.md](https://github.com/horizon-rust/horizon-mods/blob/main/REVIEWING.md): bugs don't hold
a listing, and small problems in the submission are fixed for you.""",
            )


if __name__ == "__main__":
    unittest.main()
