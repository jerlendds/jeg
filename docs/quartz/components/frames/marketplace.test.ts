import { mkdtemp, rm, utimes } from "node:fs/promises"
import { tmpdir } from "node:os"
import { join } from "node:path"
import assert from "node:assert/strict"
import test from "node:test"
import { render } from "preact-render-to-string"
import { discover, listingPages, marketSlug, snapshot, topic, type Listing } from "./marketplace"
import { resolveFrame } from "./index"

const sha = "abc12345".repeat(5)
const repo = {
  owner: { login: "maker" },
  name: "palette",
  description: "<script>example</script>",
  updated_at: "2026-12-01T00:00:00Z",
  topics: [topic],
  private: false,
}

function html(marketplace: Listing) {
  return render(
    resolveFrame("marketplace").render({
      componentData: {
        fileData: { slug: marketSlug(marketplace.page), marketplace },
        allFiles: [],
      },
      footer: [],
    } as never),
  )
}

test("topic pages filter exact public matches, deduplicate and pin covers to HEAD", async () => {
  const mods = await discover(async (path) => {
    if (path.startsWith("/search/")) {
      assert.ok(path.includes("topic:" + topic))
      return {
        total_count: 101,
        items: path.endsWith("page=1")
          ? [
              repo,
              { ...repo, name: "hidden", private: true },
              { ...repo, name: "other", topics: ["jeg-mod"] },
            ]
          : [repo, { ...repo, name: "empty", updated_at: "2026-12-02T00:00:00Z" }],
      }
    }
    if (path === "/repos/maker/empty/commits/HEAD") return null
    if (path === "/repos/maker/palette/commits/HEAD")
      return { sha, commit: { tree: { sha: "tree" } } }
    assert.equal(path, "/repos/maker/palette/git/trees/tree")
    return {
      tree: [
        { path: "preview.png", mode: "100644" },
        { path: "cover.webp", mode: "100644" },
      ],
    }
  })
  assert.deepEqual(
    mods.map((m) => m.name),
    ["empty", "palette"],
  )
  const page = html(listingPages({ mods, status: "live" })[0])
  assert.ok(page.includes("https://raw.githubusercontent.com/maker/palette/" + sha + "/cover.webp"))
  assert.ok(page.includes("https://github.com/maker/palette/commit/" + sha))
  assert.match(page, /&lt;script/)
  assert.match(page, /No commits/)
  assert.match(page, /Dec 1, 2026/)
})

test("static pages link both ways without skipping results", () => {
  const mods = Array.from({ length: 25 }, (_, i) => ({
    author: "a",
    name: String(i),
    description: null,
    updated: repo.updated_at,
  }))
  const pages = listingPages({ mods, status: "live" })
  assert.deepEqual(
    pages.map((p) => p.mods.length),
    [12, 12, 1],
  )
  assert.deepEqual(
    pages.flatMap((p) => p.mods),
    mods,
  )
  assert.match(html(pages[0]), /rel="next" href=".\/marketplace-page-2"/)
  assert.match(html(pages[1]), /rel="prev" href=".\/marketplace"/)
  assert.doesNotMatch(html(pages[2]), /rel="next"/)
  for (const status of ["cached", "unavailable", "live"] as const) {
    assert.match(
      html(listingPages({ mods: [], status })[0]),
      /GitHub was unavailable|Listing unavailable|No mods yet/,
    )
  }
})

test("builds reuse recent listings and back off after a GitHub refusal", async (t) => {
  const dir = await mkdtemp(join(tmpdir(), "jeg-market-"))
  t.after(() => rm(dir, { recursive: true, force: true }))
  let blocked = false
  const fetch = t.mock.method(globalThis, "fetch", async () =>
    blocked
      ? new Response(null, { status: 403, headers: { "retry-after": "60" } })
      : Response.json({ total_count: 0, items: [] }),
  )
  const warn = t.mock.method(console, "warn", () => {})
  assert.equal((await snapshot(dir, false)).status, "live")
  blocked = true
  assert.equal((await snapshot(dir, false)).status, "live")
  assert.equal(fetch.mock.callCount(), 1)
  await utimes(join(dir, "marketplace.json"), 0, 0)
  assert.equal((await snapshot(dir, false)).status, "cached")
  assert.equal((await snapshot(dir, false)).status, "cached")
  assert.equal(fetch.mock.callCount(), 2)
  assert.equal(warn.mock.callCount(), 1)
  await rm(join(dir, "marketplace.json"))
  assert.equal((await snapshot(dir, false)).status, "unavailable")
  assert.equal(fetch.mock.callCount(), 2)
  blocked = false
  assert.equal((await snapshot(dir, true)).status, "live")
  assert.equal(fetch.mock.callCount(), 3)
})
