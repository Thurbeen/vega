# The film of VEGA

[The film](https://github.com/Thurbeen/vega/releases/download/media/vega-tour.mp4)
takes 50 seconds and has no sound. Its captions are in the picture and in
[a file of their own](https://github.com/Thurbeen/vega/releases/download/media/vega-tour.vtt).

The window is a released VEGA with Fleet on a scratch store, and every press goes
through the real program. The request, the shop, the workers and what they say are made
up. A script plays the agents, so no model runs. Waiting is cut out, the film
plays at one and a half times the real speed, and the pointer is
drawn in.

## The film in words

| Scene | Caption | What happens |
| --- | --- | --- |
| The sign | VEGA runs your coding agents. You talk to one. | The sign of VEGA is drawn in a night sky: a green star with three lines, each to a diamond. |
| The order | Say what you need, in plain words. | A person types "Let shops export their orders as CSV. And fix the login loop on phones." The order stands above the input while VEGA works on it. |
| The sky | Each piece of work goes to a worker of its own. | Four small green stars come out of the star of VEGA, three for the export and one for the login. A line joins each of the two export workers that follow the plan to the star of the plan; a dotted line ties that star and the star of the login to VEGA. VEGA answers "Starting." |
| One worker | Open a star to see what its worker does now. | The star of the login worker opens a panel. It runs the login tests on a small screen, and it found that the login forgets which page you came from. |
| The decision | A worker needs a decision? You get one card. | A card comes up: the plan of the CSV export is ready, with two decisions inside. |
| | Read the plan, and choose where the choice stands. | The plan fills the window. Exports above 50,000 orders are written in the background, and the old export stays until March. |
| | One button sends all answers. | The button sends both answers, and the plan goes away. |
| The go | This worker asks before it merges. | A second card asks "Merge the login fix?" with "Merge it" and "Not yet". The person presses "Merge it", and a line offers Undo. |
| The result | Finished work waits on the shelf. | The three stars of the export leave the sky, and a small picture lands above the input. |
| | Open it in place, and try it. | The page that the worker made opens in the window: a list of three orders. The button "Export as CSV" shows the file. |
| Quiet | Nothing needs you. | The sky is empty again but for the sign of VEGA. |
| | github.com/Thurbeen/vega | The last picture says how to get VEGA, which release was filmed and what is made up. |

## Record it again

```sh
(cd crates/vega/page && pnpm install)
scripts/demo/record.sh --check     # walks every scene and records nothing
scripts/demo/record.sh FOLDER      # writes vega-tour.mp4, .gif, .vtt and -poster.png
```

It needs Linux with `fleet`, `git`, Node, Chromium (`CHROME_BIN` names another one than
`/usr/bin/chromium`) and, to record, `ffmpeg`, and says what is missing. It takes the newest
release of VEGA, or the program that `VEGA_BIN` names, and works in a scratch folder that
it removes. It stops when a scene no longer works as written, and when a scene shows the
name of this computer, your name or a path. `KEEP=1` keeps the folder
and prints its path: `--check` leaves a picture of each scene there, and a scene that fails
leaves `failed.png`.

The words are in `scripts/demo/story.json`, and the plan and the page of the workers in
`scripts/demo/pages`. Look at the film before you publish it, then put the four files on
the release `media`, whose address stays:

```sh
gh release upload media --repo Thurbeen/vega --clobber FOLDER/vega-tour*
```
