# Recorded bank answers

Answers the built-in media bank adapters are tested against (#440). No key
was used and nothing was paid.

- `commons-pictures.json`, `commons-footage.json`: Wikimedia Commons's
  `action=query` search with `imageinfo` and `extmetadata`, recorded
  2026-12-09. Edited after recording: the result with `index` 4 had its
  `Credit` changed to a YouTube link (a result copied from a network) and the
  one with `index` 5 was given Commons's `personality|trademarked`
  restrictions.
- `openverse-images.json`: Openverse's `/v1/images/` anonymous search,
  recorded 2026-12-09 and cut to six results. Edited: the fifth result's
  licence was changed to `by-nc 2.0` (refused) and the sixth to `sampling+`
  (unknown).
- `nasa-search.json`, `nasa-video.json`, `nasa-asset-video.json`: the NASA
  Image and Video Library's `/search` and `/asset/{nasa_id}`, recorded
  2026-12-09 as they came. `PIA09879` is credited to JPL and the Space
  Science Institute, so its licence is unknown.
- `pexels-photos.json`, `pexels-videos.json`, `pixabay-images.json`,
  `pixabay-videos.json`: written from each bank's API documentation
  (checked 2026-12-09), since recording them needs a key. The second Pexels
  photo's photographer links to Instagram, and the second Pixabay picture's
  tags hold markup, a mention and a tag.
- `openverse-image.json`, `nasa-none.json`: Openverse's `/v1/images/{id}/`
  and the NASA library's `/search?nasa_id=` for an id it does not have,
  recorded 2026-12-09 as they came, for the page re-check before publishing
  (#442). `commons-missing.json` is written from the MediaWiki API's
  documentation: a page id with no page answers as `missing`.
- `custom-archive.json`: written for the custom bank adapter (#443) in the
  layout of the bank description example in `docs/spec/dossier.md`: a
  result under CC BY 4.0 with markup in its title, one stating two licences
  (one unmapped), one whose files are on a host the description does not
  list, one under a licence the description does not map, and one with no
  id. No real bank is described.
- `oembed-youtube.json`, `oembed-vimeo.json`, `oembed-x.json`,
  `oembed-tiktok.json`: each network's oEmbed answer, recorded 2026-12-22
  as it came (laid out over lines). X names no title; TikTok names neither
  title nor author, whatever the video.
