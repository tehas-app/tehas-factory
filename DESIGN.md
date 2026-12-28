# Design System: beesknees26

## Overview

The site has one design, beesknees26: a business application in ink and one
muted green. White panels with faint edges and soft shadows stand on a
near-white ground, in IBM Plex, with no motion. It draws the manual and the
plain dashboard.

The pages are drawn from role tokens, and the theme,
`host/fun/theme-beesknees26.css`, gives them values. The stylesheets, the
scripts and the markup name no colour, typeface or shadow of their own;
`test/theme_test.sh` holds them to that, and holds each page to the theme.
Neither server rewrites a stylesheet path.

`host/fun/pages.css` takes its colours, sizes and corners from the theme too. No
page of tehas links it: Obeya and industry's workshop take its rules. The
manual and the plain dashboard draw their header and footer from `manual.css`.

## Tokens

| Token | What it is for |
| --- | --- |
| `--font`, `--font-code`, `--font-smoothing` | The two typefaces |
| `--type-small`, `--type-body`, `--type-big`, `--radius` | The sizes of `pages.css`; its corners are multiples of `--radius` |
| `--modes` | The sets the theme has: `light`, or `light dark` with a dark set a page's mode button can switch to |
| `--field`, `--field-pattern` | The ground everything stands on |
| `--surface`, `--surface-quiet`, `--surface-head` | Panel faces, quiet states and the footer, panel heads and the header |
| `--accent`, `--accent-soft` | What is chosen: the current page, the selected tab, an open row |
| `--text`, `--text-quiet`, `--text-faint` | The three text levels |
| `--text-cool`, `--text-warm` | Quiet links; strong text and issue numbers |
| `--text-on-good`, `--text-on-bad` | Text on a state's colour |
| `--line`, `--edge`, `--frame` | Outlines: colour, width, and both as a border. Layout that steps over an outline counts in `--edge` |
| `--rule` | Dividers inside a panel |
| `--focus` | The outline of what has the focus |
| `--screen`, `--screen-text`, `--screen-quiet` | The dark screens: the console and code blocks |
| `--bar`, `--bar-text`, `--bar-quiet` | The top bar of `pages.css` |
| `--good`, `--bad` | State: the run pill and closed epics, an error's edge |
| `--shadow-*`, `--ring`, `--stripe` | Depth; `-up` is the same object lifted |
| `--lift`, `--press`, `--press-sign` | Movement of what is pressed: none |
| `--stage-*` | The stages of the line on a page that draws it, each with a pale face |
| `--band-*`, `--piece-*` | Series colours, for a view that draws a chart |

Text and quiet text are at least 4.5:1 on their grounds. The dark set is drawn
only where a page sets `data-mode="dark"` at the viewer's pick, never from the
system setting. The logo, `host/fun/favicon.svg`, keeps its own colours.

## Components

### Header

A band that stays at the top of the window: the logo, the wordmark and the
word FACTORY, and the site menu ending in an underlined link to the project on
GitHub. On phones the wordmark gives way to the logo alone. Everything that
sticks or scrolls to an anchor clears the header's height: `--header` in
`manual.css`, per width band.

### Production Console

A dark screen with the running cycle's output, followed as it grows. It is the
only live text of the page, and is labelled as such.

When more than one cycle can be shown, a row of tabs stands above the screen:
one per running cycle, named by its issue number, and one for the cycle that
finished last, marked ENDED. The selected one has the accent. A tab is at least
48px tall.

### Manual Page

The manual and the plain dashboard wear one header and footer around one text
block, a panel whose title is its head. Beside it stands the list of the
manual's pages, the current one marked; below 900px the list lies across the
top.

- **Text:** lines of at most 80 characters. Second headings sit on a rule,
  third headings are capitals behind an accent bar.
- **Emphasis:** no bold and no italic in the text. Strong text has a colour,
  emphasised text a dotted rule under it.
- **Code:** inline on the quiet surface; a block is a dark screen.
- **Tables:** a rule between rows. They scroll sideways before they squeeze.

## Do's and Don'ts

- **Do** take every colour, typeface and shadow from a token.
- **Do** keep the Tehdas ASCII logo and its credit in the footer.
- **Don't** add gamified productivity: no points, streaks, badges,
  leaderboards or confetti that score people or their work.
- **Don't** drift toward the dark navy SaaS dashboard with stat tiles and cyan
  accents.
- **Don't** let demoscene styling spread beyond the footer.
- **Don't** invent progress: no fake commands, random verdicts or motion that
  implies work is happening.
- **Don't** let copy cheer.
