import { mkdir, readFile, rename, stat, unlink, writeFile } from "node:fs/promises"
import { defaultProcessedContent, type ProcessedContent } from "../../plugins/vfile"
import type { FullSlug } from "../../util/path"

export const topic = "jeg-community-mod"
const pageSize = 12
const hour = 60 * 60 * 1000

class RefreshBlocked extends Error {
  constructor(
    status: number,
    readonly until: number,
  ) {
    super(`GitHub ${status}. Automatic refresh resumes at ${new Date(until).toISOString()}`)
  }
}

interface Repo {
  owner: { login: string }
  name: string
  description: string | null
  topics: string[]
  updated_at: string
  private: boolean
}

export interface Mod {
  author: string
  name: string
  description: string | null
  updated: string
  sha?: string
  cover?: string
}

export interface Listing {
  mods: Mod[]
  total: number
  page: number
  pages: number
  status: "live" | "cached" | "unavailable"
}

declare module "vfile" {
  interface DataMap {
    marketplace?: Listing
  }
}

async function github(path: string) {
  const token = process.env.GITHUB_TOKEN
  const response = await fetch("https://api.github.com" + path, {
    headers: token ? { Authorization: "Bearer " + token } : {},
    signal: AbortSignal.timeout(12000),
  })
  if (response.status === 409 && path.endsWith("/commits/HEAD")) return null // empty repository
  if (response.status === 403 || response.status === 429) {
    const now = Date.now()
    const retry = Number(response.headers.get("retry-after")) * 1000
    const reset = Number(response.headers.get("x-ratelimit-reset")) * 1000
    const until = retry > 0 ? now + retry : reset > now ? reset : now + 5 * 60 * 1000
    throw new RefreshBlocked(response.status, until)
  }
  if (!response.ok) throw new Error(`GitHub ${response.status} for ${path}`)
  return response.json()
}

export async function discover(get = github): Promise<Mod[]> {
  const repos = new Map<string, Repo>()
  for (let page = 1; ; page++) {
    const result = await get(
      `/search/repositories?q=topic:${topic}+is:public+fork:true&sort=updated&per_page=100&page=${page}`,
    )
    if (result.incomplete_results || result.total_count > 1000)
      throw new Error("Incomplete GitHub search")
    for (const repo of result.items as Repo[]) {
      if (!repo.private && repo.topics.includes(topic))
        repos.set(repo.owner.login + "/" + repo.name, repo)
    }
    if (page * 100 >= result.total_count) break
  }

  const mods: Mod[] = []
  const entries = [...repos.entries()]
  // Bound concurrency even for a large topic.
  for (let i = 0; i < entries.length; i += 4) {
    const batch = await Promise.all(
      entries.slice(i, i + 4).map(async ([id, repo]): Promise<Mod> => {
        const mod: Mod = {
          author: repo.owner.login,
          name: repo.name,
          description: repo.description,
          updated: repo.updated_at,
        }
        const head = await get(`/repos/${id}/commits/HEAD`)
        if (!head) return mod
        if (!/^[0-9a-f]{40}$/.test(head.sha)) throw new Error("Invalid commit")
        mod.sha = head.sha
        const root = await get(`/repos/${id}/git/trees/${head.commit.tree.sha}`)
        const files = new Set<string>(
          root.tree
            .filter((f: { mode: string }) => f.mode === "100644" || f.mode === "100755")
            .map((f: { path: string }) => f.path),
        )
        mod.cover = ["cover.png", "cover.webp", "cover.jpg", "cover.jpeg", "preview.png"].find(
          (name) => files.has(name),
        )
        return mod
      }),
    )
    mods.push(...batch)
  }
  return mods.sort(
    (a, b) =>
      b.updated.localeCompare(a.updated) ||
      (a.author + "/" + a.name).localeCompare(b.author + "/" + b.name),
  )
}

export async function snapshot(
  directory = ".quartz-cache",
  force = process.env.JEG_MARKETPLACE_REFRESH === "1",
): Promise<Pick<Listing, "mods" | "status">> {
  const cache = directory + "/marketplace.json"
  const cooldown = directory + "/marketplace-retry"
  let previous: Mod[] | undefined
  try {
    const data = JSON.parse(await readFile(cache, "utf8"))
    if (Array.isArray(data)) previous = data
    if (!force && previous && Date.now() - (await stat(cache)).mtimeMs < hour)
      return { mods: previous, status: "live" }
  } catch {
    // A missing or unreadable snapshot needs a fresh search.
  }
  const fallback = previous
    ? { mods: previous, status: "cached" as const }
    : { mods: [], status: "unavailable" as const }
  if (!force && Number(await readFile(cooldown, "utf8").catch(() => "")) > Date.now())
    return fallback

  let mods: Mod[]
  try {
    mods = await discover()
  } catch (error) {
    if (error instanceof RefreshBlocked) {
      try {
        await mkdir(directory, { recursive: true })
        await writeFile(cooldown, String(error.until))
      } catch {
        console.warn("Could not save marketplace retry time")
      }
    }
    const reason = error instanceof Error ? error.message : String(error)
    console.warn(
      `Marketplace: ${reason}. ${previous ? "Using saved listing" : "No saved listing"}.`,
    )
    return fallback
  }
  try {
    await mkdir(directory, { recursive: true })
    const temp = cache + "." + process.pid
    await writeFile(temp, JSON.stringify(mods))
    await rename(temp, cache)
    await unlink(cooldown).catch(() => {})
  } catch (error) {
    console.warn("Could not save marketplace cache", error)
  }
  return { mods, status: "live" }
}

export function listingPages({ mods, status }: Pick<Listing, "mods" | "status">): Listing[] {
  const pages = Math.max(1, Math.ceil(mods.length / pageSize))
  return Array.from({ length: pages }, (_, i) => ({
    mods: mods.slice(i * pageSize, (i + 1) * pageSize),
    total: mods.length,
    pages,
    page: i + 1,
    status,
  }))
}

export function marketSlug(page: number): FullSlug {
  return (page === 1 ? "marketplace" : "marketplace-page-" + page) as FullSlug
}

// Fetch once per build, before Quartz distributes page rendering to workers.
export function marketplaceBuilder() {
  let pending: ReturnType<typeof snapshot> | undefined
  return async (content: ProcessedContent[]) => {
    const source = content.find(
      ([, file]) =>
        file.data.slug === "marketplace" && file.data.frontmatter?.view === "marketplace",
    )
    if (!source) return content
    const [first, ...rest] = listingPages(await (pending ??= snapshot()))
    const data = source[1].data
    data.marketplace = first
    return [
      ...content,
      ...rest.map((marketplace) =>
        defaultProcessedContent({
          ...data,
          marketplace,
          slug: marketSlug(marketplace.page),
          frontmatter: { ...data.frontmatter!, title: "Marketplace · Page " + marketplace.page },
        }),
      ),
    ]
  }
}
