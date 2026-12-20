import { mkdir, readFile, rename, writeFile } from "node:fs/promises"
import { defaultProcessedContent, type ProcessedContent } from "../../plugins/vfile"
import type { FullSlug } from "../../util/path"

export const topic = "jeg-community-mod"
const pageSize = 12
const cache = ".quartz-cache/marketplace.json"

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

async function snapshot(): Promise<Pick<Listing, "mods" | "status">> {
  let mods: Mod[]
  try {
    mods = await discover()
  } catch (error) {
    console.warn("Marketplace refresh failed", error)
    try {
      return { mods: JSON.parse(await readFile(cache, "utf8")), status: "cached" }
    } catch {
      return { mods: [], status: "unavailable" }
    }
  }
  try {
    await mkdir(".quartz-cache", { recursive: true })
    const temp = cache + "." + process.pid
    await writeFile(temp, JSON.stringify(mods))
    await rename(temp, cache)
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
