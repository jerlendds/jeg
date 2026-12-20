import { existsSync, readdirSync, readFileSync } from "fs"
import { join } from "path"

/**
 * Facts about the Jeg repository, read at build time so the landing page cannot go stale:
 * the upstream pin and the common patch stack. When the site is built away from the
 * repository (no `../patches`), both are empty and the page omits them.
 */

export interface Patch {
  name: string
  added: number
  removed: number
}

export interface RepoFacts {
  tag?: string
  commit?: string
  patches: Patch[]
}

let cached: RepoFacts | undefined

export function repoFacts(): RepoFacts {
  if (cached) return cached
  const root = join(process.cwd(), "..")
  const pinPath = join(root, "upstream", "stable.json")
  const patchDir = join(root, "patches")
  const pin = existsSync(pinPath) ? JSON.parse(readFileSync(pinPath, "utf8")) : {}
  const files = existsSync(patchDir)
    ? readdirSync(patchDir)
        .filter((f) => f.endsWith(".patch"))
        .sort()
    : []
  const patches = files.map((file) => {
    const lines = readFileSync(join(patchDir, file), "utf8").split("\n")
    return {
      name: file.replace(/\.patch$/, ""),
      added: lines.filter((l) => l.startsWith("+") && !l.startsWith("+++")).length,
      removed: lines.filter((l) => l.startsWith("-") && !l.startsWith("---")).length,
    }
  })
  cached = { tag: pin.tag, commit: pin.commit?.slice(0, 7), patches }
  return cached
}
