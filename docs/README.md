# Quartz v5

> “[One] who works with the door open gets all kinds of interruptions, but [they] also occasionally gets clues as to what the world is and what might be important.” — Richard Hamming

Quartz is a set of tools that helps you publish your [digital garden](https://jzhao.xyz/posts/networked-thought) and notes as a website for free.

🔗 Read the documentation and get started: https://quartz.jzhao.xyz/

[Join the Discord Community](https://discord.gg/cRFFHYye7t)

## Jeg marketplace

Run `npm run quartz -- build` from `docs/`. Builds reuse a successful
community listing for one hour. To force a new search, run
`JEG_MARKETPLACE_REFRESH=1 npm run quartz -- build`.
The `marketplace` frame uses one GitHub search request per 100 results
and up to two additional requests per repository. Set `GITHUB_TOKEN` in
the build environment for larger catalogs. Only public repositories with
the exact `jeg-community-mod` topic qualify.

Quartz writes 12 entries per page, newest repository update first.
The first page lives at `/marketplace` and subsequent pages at
`/marketplace-page-2`, etc. Restart the preview server to pick up a new snapshot.
After a GitHub 403 or 429, automatic refresh waits for the reported retry
or reset time, defaulting to five minutes. A forced refresh skips this wait.
Preserve `.quartz-cache/marketplace.json` between builds to show the previous
snapshot if GitHub fails or the search exceeds 1,000 results. Without a
snapshot, the page links visitors to GitHub and reports the outage.

## Sponsors

<p align="center">
  <a href="https://github.com/sponsors/jackyzha0">
    <img src="https://cdn.jsdelivr.net/gh/jackyzha0/jackyzha0/sponsorkit/sponsors.svg" />
  </a>
</p>
