# AniWorld fixtures

These small HTML files are independently authored, minimal structural reconstructions of the public page grammar observed in the raw captures listed by `../provenance-fixtures.json`. They retain only the element grouping, selectors, and factual language/episode shapes needed by deterministic tests. Titles, slugs, episode values, link IDs and play tokens in the fixtures are synthetic.

The fixtures do not contain raw source HTML, provider descriptions, images, advertising, trackers, cookies, embedded media, or third-party scripts. The raw captures are evidence used during authoring and are not checked into this repository. AniWorld and other rightsholders retain all rights in their materials; this repository does not claim or grant a license to those materials.

## Current grammar (redesign observed 2026-12-03)

Series routes moved from `/anime/stream/{key}/staffel-N/episode-M` to `/anime/{key}/staffel-N/episode-M`; canonical links are now relative paths.

- `recent.html`: `Neue Episoden` h1, then one `table.new-episodes-table` whose header fixes the columns `Datum | Tag | Anime | Staffel | Episode | Sprache`. Each `tbody tr[data-kind]` holds a `dd.mm.yyyy HH:MM` date cell, one series link, `Sxx`/`Exx` badges and a `span.track-lang-compact[aria-label]` such as `Deutsch · Untertitel` or `Deutsch · Synchron`. One synthetic DE_SUB row, one synthetic DE_DUB row, and the hidden `tr.new-episodes-empty` placeholder that the page always ships for its client-side filter. Films are listed as season 0 (`/anime/{key}/staffel-0/episode-N`, badges `S00` and `E0N`) and are read as films without a source season; the older `/filme/film-N` route is still accepted.
- `series.html`: canonical `/anime/fixture-series/staffel-1` (a season-less overview is served with its first season as canonical) and `h1.series-hero__title`.
- `episode.html`: `h1.episode-title > span.episode-title__context` carrying `Title · Staffel N · Episode M`, and `div.host-bar` with `.hb-langs button.hb-lang[data-track-key]` plus `li.hb-host-li[data-track-key][data-hb-link-id] > button.hb-host-item[data-link-id][data-play-url][data-language-label]`. Track keys are `ja+de` (German subtitles) and `ja+en` (English subtitles); `de` (German audio) is exercised by tests.

## Calendar and postponements since 1.0.5 (observed 2026-12-06)

- `calendar-api.json`: the shape of `/api/calendar?v=1`, which the calendar page renders client-side since the redesign: an object of `YYYY-MM-DD` days, each an array of rows with `date`, `time`, `title`, `season`, `episode`, `url`, `audio_lang`, `subtitle_lang` and `track.key` (`ja+de` German subtitles, `de` German audio, `ja+en` skipped). The link names the season page before a release and the episode page after it; films are season 0 and link `/anime/{key}`, `/staffel-0` or `/staffel-0/episode-N`. Two synthetic series, one released and one not, plus a film.
- `postponement-faq.html`: the pinned FAQ thread `/faqs/15422`, which redirects to a slug naming its last edit (`/faqs/15422-animeverschiebungen-0612-1415`). Title in the page's only h1, notice in `article.faq-question.faq-highlighted > div.small`; coordinate lines lost their bullet (`S01 E07`) and dates carry the year. A reply article with a coordinate shows that only the first post is read.

## Retained legacy grammar

- `calendar.html` keeps the 2026-09-30 `calendarList` card grammar; only its links follow the new route form. A calendar answer that is not JSON is still read with it.
- `postponement.html` keeps the 2026-09-30 `supportFAQArticle supportFAQHighlight` grammar with bulleted coordinates, still accepted.

## Negative fixtures

The targeted negative fixtures are synthetic mutations of the shapes above: `unknown-track.html` has an unrecognized language label, `duplicate-row.html` repeats the DE_SUB row, `malformed-date.html` has an impossible date, `truncated.html` ends inside the first row's series link, `bot.html` is a generic challenge response, and `missing-episode.html` omits the `episode-title__context` that carries season and episode. None is a live capture.
