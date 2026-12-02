# Changelog

All notable changes to specify-pmi (formerly specify-core and specify-core-rust). The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow
[Semantic Versioning](https://semver.org/).

## Unreleased

## 0.4.0 (2026-12-02)

Specify 0.4.0 hands all of its geometry to quiddity and haecceity 0.7.0. Every dimension it suggests is planned by quiddity's dimension planner. Every face, hole, datum candidate, distance, depth, mesh, layout and revision change comes from quiddity or haecceity. Specify chooses what to ask about, which defaults to suggest and how to word them. What the view shows before Save is what Save writes.

### What's new

- **Dimensions come from quiddity's planner.** Turned diameters, envelope lengths, every plane level, hole locations and depths are planned by quiddity. A file's own dimensions are taken into account, so nothing is dimensioned twice in one direction. A length to a round end is written on that end at its tangent point; where no cylinder touches the end, the location is left out and Save's report says why.
- **Holes are dimensioned step by step.**
  - Each step of a hole is dimensioned on its own cylinder: counterbores, spotfaces, far-end steps and small lips each get their own size and depth. The hole's own size is on the bore alone, never on its counterbore's face.
  - Depths are measured from the face a hole opens on; under a counterbore, spotface or countersink, from that step's floor. A threaded blind hole's drilling depth is the bore's length plus its mouth chamfer.
  - Equal holes are asked about as one set, as a drawing's callout groups them.
- **Datums.**
  - Defaults follow the datums you choose: give A another face and B and C are suggested square to it, never on a face another datum has.
  - On a turned part, datum B is suggested only when a geometric tolerance cites it. Without B, lengths are measured from a flat end face.
  - A datum set up by targets (NIST CTC-02) is read as placed, and a datum whose targets lie on no face of the part is never guessed.
- **What you see before Save is what Save writes.**
  - The 3D view draws the engine's own layout, laid out with the same engine that writes the file, so callouts do not move after Save.
  - Callouts are drawn with the strokes Save writes: the same lettering, size and place before and after Save.
  - Balloon numbers and callout text before Save are Save's. A balloon stands in the same place before and after Save, and every balloon on a part is one size.
  - A held change to a stated item is drawn as the change.
  - Accept all no longer offers anything Save cannot write.
- **Three colours say what is in the file, what is suggested and what you accepted.** In the 3D view, the notes block and the Characteristics table: dark blue is what the file states, purple a suggestion nobody has accepted, amber what you accepted and Save has not written yet. A colour key lists the three whenever anything other than the file's colour is on screen. What you accepted stays drawn whatever the Show menu says.
- **Callouts are placed clear of the part's edges and of each other's lines.** A hole's callouts stand at its mouth; a feature's size, thread, knurl and frame stand as one stack; balloons take the nearest clear spot beside their callout.
- **Edits are applied as asked.**
  - A datum moved to another face, a hole function changed, or another material is written.
  - An answer the file already states is no edit, so saving again is idempotent.
  - Removing a row and answering it again in one Save keeps the answer.
  - Saving again keeps the part's one "PMI callouts" view instead of adding numbered copies.
- **Inch parts.** New PMI on an inch part is written in inches, exactly where the value is an exact inch value. Millimetre files are written as before.
- **Revisions.** A revision comparison uses quiddity's correspondence: how each face moved, whether it was trimmed, where each feature sits. Each paired requirement is listed once.
- **Saved views and other software.**
  - The written "PMI callouts" view has a camera looking at the part from the front.
  - A file whose own PMI is drawn as curves gets new callouts drawn as curves too.
  - Notes, threads and knurls read as the file writes them ("GENERAL TOLERANCES ISO 2768-m", "M3×0.5-6g; 20 THREAD LENGTH").
- **The app** lists what a Save did not write, with the reason. `specify-pmi --version` prints the version.

### What changes in behaviour

- **Saving is by edit list everywhere.** The whole-intent writers are removed. A host that saved an intent must send an edit list (`docs/session.md`).
- **An analysis saved by an earlier version is refused** when used without its STEP ("analyse the part again"). Saving always reads the STEP afresh.
- **Outline and level lengths are General dimensions**, not Basic; holes keep their Basic locations from the datum planes.
- **Tilted faces follow the part's process**: dimensioned along their normal on machined, printed and sheet-metal parts; within 5° treated as draft on moulded and cast parts. A part whose process is not stated is machined.
- **"Hide callouts facing away" is off by default**: a callout on the far side is drawn as seen from behind.
- **Layout choices no longer depend on rounding**, and the browser and native builds gave the same mesh and the same placement on the parts compared.

### For hosts (`@draftwright/specify-ui`, the Rust crate, Python)

- `useSpecifyHost` / `SpecifyHost` is the host side of the review as one piece: the whole review, errors, the drawn scene, held edits that survive a reload, waiting answers. A host can save and rematch with the package alone.
- `SpecifyReview` takes `keepsDefaults`, set by the host's `reviewProps` when its Save writes Specify's defaults: every suggestion then counts as accepted. `kept` counts as accepted too.
- `@draftwright/specify-ui/helpers` exports `NOTES_BLOCK` and `isNotesBlock`, and a test fails if any of its exports disappears without notice. `PmiExisting.provenance` and `waitingOf` are public.
- A newer analysis schema or newer saved answers are refused rather than silently dropped. A panic in the Python bindings is a `specify_pmi.SpecifyError`.

### Known issues

- **A file with its own PMI presentation can show callouts before Save where Save does not put them**: Save avoids the file's existing callouts, which the view before Save does not see.
- **On a reopened file that already carries PMI, a requirement you add that brings datum B is not drawn before Save**; Save adds B on the shoulder and writes the requirement, and the panel says so.
- **After a Save that changes a part note, the reopened file shows the notes block laid out again** rather than as the file places it; the file itself is right.
- **In an isometric view, callouts in different annotation planes can overlap**; each plane's own view keeps them apart. In an angled view a balloon can sit beside a neighbouring callout (GRM-03: the thread's balloon at the knurl note's end); the axis views are clear. Fixed when quiddity reserves each balloon's place (quiddity#431).
- **Callout text heights differ on a small part**: a long callout (a thread, a knurl note) is drawn smaller to fit, and frames are slightly smaller than dimensions. Fixed in the next quiddity release.
- **Balloons on a file saved by an earlier version can sit differently** from those on a freshly saved one. Reopening a file that has a "PMI callouts" view lays its callouts out once more to place its balloons (the flanged spool's scene: about 1.4 s instead of 1.0 s the first time).
- **Holes on one axis (a shaft's two ends) keep their callouts at the hole, inside the part**; NIST CTC-02's datum-target symbols stand beside their points, some across the outline.
- **On a cast part with tilted walls (NIST CTC-02), dimensions between drafted faces are planned with unrounded values** and drawn with dimension lines far longer than the part (quiddity#407).
- **On a small part (about 30 mm) Solid Edge redraws the PMI it recognises far larger than the part**: no text size is written for an importer to use (quiddity#416).
- **On an inch file, suggested and typed tolerances are metric values converted** (#228).
- **A length given only a tolerance in the same Save as a requirement that brings datum B is measured from B**; the report says B was added (#341).
- **The first mesh of a face that does not converge takes longer than in 0.3.0**: on the two reported files 1.19× and 1.55× as long (a 256-shell housing, a twisted B-spline face). The 3D view's layout takes about 0.38 s on GRM-01 and 2.5 s on a flanged spool (native).
- Not yet seen on a part: a file's own location to a curved end may not reach the planner; a ± hole location measured from a datum plane quiddity does not list may lose that datum's locations; an answered row could be missing from the preview.

### Every change, as the 0.4.0 candidates made them

The detail behind the summary above, as it was recorded through the seven release candidates.

- **`specify-pmi --version` prints the version.** `specify-pmi --version` (or `-V`) prints
  "specify-pmi" and the version, for example `specify-pmi 0.4.0-rc.6`, and exits without
  needing a command (#363).

- **Built on quiddity and haecceity 0.7.0-rc.9**: saving again keeps the part's one "PMI
  callouts" view (quiddity#418: a save that changed something added another numbered view and
  left the old ones empty); the saved view's camera looks at the part from the front, so the
  general notes no longer read mirrored in Solid Edge (quiddity#417); faster meshing on faces
  that do not converge, the meshes unchanged.

- **Inspection balloons stand in the same place before and after Save, at one size.** A reopened
  file's callouts were drawn without knowing which strokes are text, frame or leader, so their
  balloons moved and changed size after Save. Where a file's callout is, stroke for stroke, the
  engine's own layout of what the file states, it is now drawn knowing them, and its balloon is
  placed as before Save. Recognised by its form, callout by callout; another tool's callouts are
  drawn as before. Every balloon on Specify's callouts is one size: the height of a frame's text.
  A file saved by an earlier version, or reopened under another kernel version, can still place
  balloons differently (quiddity#431 will report this itself).

- **A bolt circle no longer stops the review** (#361). On a part whose hole pattern is located by
  its bolt circle (the cadgenbench flanged spool, position tolerances), the review failed with "a
  size has no 'upper'" while Save would write: the "sized twice" check took the bolt circle's basic
  ⌀90 for a second size of the holes it locates, and could not word it. A basic size is exact and
  is no longer counted, and a warning that cannot be worded no longer stops the review.

- **Callouts look the same before and after Save.** Before Save, the 3D view replaced the engine's
  text strokes with its own text in IBM Plex Mono, sized per callout with a floor and a ceiling, so
  the face and the sizes changed at Save (0.4.0-rc.6, GRM-03). Now Specify's callouts are drawn by
  the engine's own strokes, as the saved file draws them: the same face, size and place before and
  after Save. A hole's held full-thread depth is drawn by its thread callout ("M2×0.4-6H ↧ 6.5")
  instead of as a separate "6.5" label. Hosts: `data-drawn-texts` still counts the texts drawn,
  stroked or set.

- **Amber is drawn whatever the Show menu says.** On 0.4.0-rc.6, unchecking "In the file" also hid
  what you had accepted but not saved, and Specify's notes block with it: the live scene states an
  accepted suggestion as the file Save writes would, so it was taken for the file's own. Now amber
  callouts, labels and the notes block stay drawn whichever of "In the file", "Suggested by
  Specify" and "General dimensions" is unchecked: "In the file" hides only the dark blue, "Suggested
  by Specify" only the purple, and once saved an item follows "In the file". "Hide callouts facing
  away" still hides amber callouts on the far side.

- **CI: a release bump runs in minutes.** A change that only moves Specify's own version fields,
  plus any documentation (the changelog and the docs no suite reads), skips the Rust, UI and
  browser suites on its pull request and on the push to main. It still builds the WASM package
  and runs what a release needs: the lockstep and tools checks, the WASM API snapshot and
  changelog acknowledgement, the size budget, the npm pack and the kernel-tag guard.
  `tools/version_only.py` decides it, and fails closed: any other changed line means the full
  suite.
- **Three colours tell what the file states, what you accepted and what Specify only suggests** (#371).
  Before, a suggested note (machined, ISO 2768-m, Ra 3.2, break edges) looked exactly like one the
  file states, and a suggested callout was drawn in a lighter blue that read as the file's. Now the
  3D view, the notes block and the Characteristics table say it the same way:
  - dark blue: in the file;
  - purple (`#9d4fb5`): suggested, not accepted;
  - amber: accepted, not saved.

  Every state is drawn in the same line style; only the colour differs. The purple was chosen to
  stay apart from the dark blue for red-green and blue-yellow colour blindness. The colour key has
  the three entries and shows whenever anything other than the file's colour is on screen, an
  amber or purple note included. Each Characteristics row's number is ringed in its state's
  colour. A balloon in the 3D view takes its callout's colour. "Suggested by Specify" still hides
  the suggestions. A fallback label that Save will add is amber even when its question is the
  current one; it was teal. Suggested fallback labels are no longer dashed, italic or faded. The
  key's words change: "In file" and "Unsaved" become "In the file" and "Accepted, not saved",
  with "Suggested, not accepted" between them.

  A suggestion is told by its question's state in the panel, not by the scene's own status: the
  live scene marks a suggestion "stated", as the file Save would write states it. A question
  answered, held (a refused edit is not: Save does not send it), or accepted counts as accepted.

  New for hosts: `SpecifyReview`'s `keepsDefaults` prop, set by `useSpecifyHost`'s `reviewProps`
  when the host's Save writes Specify's defaults (`acceptDefaults`). With it, every suggestion is
  accepted, and so amber until Save. The editor's accepted questions count as accepted when the
  host passes them as `kept`.
- **A counterbored hole's bore size is written on the bore alone** (#372). The writer put the
  bore's diameter on every cylinder of the hole, so on the editor's sample plate the ⌀22 H11 also
  named the ⌀32 counterbore's face. A reader that checks each size against its faces (Draftwright)
  refused it: "32 mm differ from nominal 22 mm". The bore's diameter now leaves out the cylinders
  the hole's steps claim (counterbores, spotfaces, far steps, lips), which carry their own sizes
  since 0.4.0-rc.2.

- **`NOTES_BLOCK` is exported from `@draftwright/specify-ui/helpers` again** (removed in 0.4.0-rc.5 without notice; the editor's tests imported it). It is the general-notes block's graphic id, `generated:general-notes`, which quiddity rc.8 keeps stable. New beside it: `isNotesBlock(graphic)`, true for that id or for a generated graphic named "General notes". A test now fails if any `./helpers` export disappears without being declared (`ui/test/helpers-exports.json`).

- **An inspection balloon takes the clear spot nearest its callout** (the 3D view). The placer tried
  every spot slid along its callout (up to eight steps) before any one step further out, so on
  GRM-03 with quiddity 0.7.0-rc.8's layout balloon 7 stood 7.8 balloon heights along its dimension
  (3.33 from its text) though a clear spot 3.6 heights from the callout was free. The spots are
  now tried nearest first.

- **Before Save, each callout Save writes is drawn where the file Save writes draws it** (#348;
  quiddity and haecceity 0.7.0-rc.8). For a part with no PMI
  presentation of its own, in millimetres or inches:
  - The live scene plans the answers Save writes with Save's own plan (`writer::apply::plan`: the
    plan `writer::apply` writes, not written), so the requirements, their notation and their
    characteristic numbers are Save's. Before, it planned every answer shown, suggestions among
    them: it showed numbers Save does not write (13 on the plate where Save writes 9, #10–#13
    with no #9) and notation it does not write ("46" on the bent bracket where, with the general
    tolerance only suggested, Save writes "46 ±0.3").
  - What Save writes is laid out as Save lays it out (quiddity's one layout engine), and
    everything else shown — suggestions, answers Save holds back with their general dimensions,
    and a notes block of the suggested part settings — is laid out around it
    (`generated_around`), never moving it. On the bent bracket the stacked dimensions no longer
    sit one tier (3.19 mm) further out before Save; on the plate, GRM-01, the thumbwheel and the
    bracket every numbered callout is drawn where the saved file draws it, to 1e-6 mm, and on
    NIST CTC-05 (inches) to the file's own precision (2e-5 mm).
  - A suggestion no spot clear of what Save writes was found for is still drawn, at the best spot
    available, and named in the scene's `placement_warnings`; none was on the parts tried.

  Outside that scope: a file with its own PMI presentation (foreign callouts or source
  placements) is drawn as before (every answer planned and laid out together beside the file's
  own graphics), and can differ from what Save writes, because the writer places new callouts
  around the file's existing ones, which that layout does not see. Known (quiddity 0.7.0-rc.8):
  on CTC-05 with only the part settings left open, the position frames of the two linear hole
  patterns are written elsewhere than the kernel's preview lays them out (28.2 and 161.5 mm).

- **A turned part's shoulder datum B is proposed only when a tolerance cites it.** A datum is
  identified only where a tolerance refers to it (ISO 5459, ASME Y14.5), so with position
  tolerances B is proposed while something's datum frame names it: an off-axis hole positioned
  from A|B, an added requirement citing B, or a C the person gives. A coaxial hole, positioned from
  A alone (the GRM-03 thumbwheel's M2), and a tolerance on the shoulder itself (perpendicularity or
  axial runout to A) do not; neither does a length measured from the shoulder, which is a dimension
  origin. Otherwise datum B is asked empty, saying why, so Specify's own default no longer earns
  a note on B. The decision is remade from the answers
  each time: a hole's function or an added requirement answered after the datums brings B back. A
  B the person chooses is kept, and noted when no geometric tolerance refers to it (the note now
  says so, rather than "not used", for any letter). In ± mode the shoulder is
  still proposed, as the face lengths are measured from. Without B the thumbwheel's lengths are
  planned from its end face. With no datum on an axis, quiddity's planner (release tag
  v0.7.0-rc.7) measures from the flat end of the axis, so a part whose
  min end is curved (cgb203) keeps its lengths without B. Re-based, none lost: GRM-05's lengths
  run from its end face 3 (14, 19, 32) instead of the shoulder 2 (14, 5) and 3 (32); the pin's
  plane 2 is 12 from end face 6, not 20 from the shoulder 1; LM10UU's four groove lengths are
  from end face 9, not 11; face_grooves' plane 8 is 6.75 from the ends 0, 4, not 6.5 from 2.
  GRM-02, the thumbwheel, threaded_connector_109 and the assembly's pin lose only datum B (and
  its number). Those parts also lose datum.B.control, B's perpendicularity control, which is
  asked only for a B: GRM-05 is answered with 16 answers, not 17; threaded_connector_109 asks
  18 questions, not 19; LM10UU has 22 characteristics, not 23. Datum B suggested empty with a
  datum.B answer of `[]` now agrees with the plan (the file's table suggested the shoulder while
  the lengths were planned without it). The empty B is a suggestion, not an answer: taking the
  defaults, or accepting its suggestion in an edit list, does not store it, so a position or
  added requirement that later cites the shoulder brings B back (on Save and the command's edit
  lists too: the shoulder is written as B with the requirement); a B the person empties stays
  none, its question saying so, and an added requirement citing it is refused, saying to fill
  datum.B in the same list, never reported unchanged; one it brings is reported ("datum B added
  on face(s) 0 for fill[…]"). A file whose only datum is A on the seat axis (as Specify now writes
  such a part) is offered the shoulder as B once something cites it; a file whose A is anything
  else proposes no letter, in its questions and its table alike, and never a face the file's
  datums are on. A secondary or tertiary datum's default is never the face an added requirement
  citing it tolerances (the plate's C under a perpendicularity of face 0): it is asked empty,
  saying why, and the requirement waits for it (refused on an edit list, "datum C's default face
  is the face being toleranced; choose datum.C"; on an edit list A too, which the plan keeps,
  warning it is measured from itself). A position that would cite such a datum but loses it is
  named in the problems: "The Ø1.7 hole position is measured from A alone, not A|B: datum B's
  default face (8) is the face extra.sq tolerances, so B is not proposed; choose datum B to
  measure it from A|B." On a file that already has PMI, a requirement citing a datum the file
  lacks says what Save does when Save brings the datum ("The parallelism you added is measured
  from datum B; Save will add datum B on face(s) 0. It is not drawn before Save on a file that
  already has PMI."), and that it has no faces and will not be written where Save cannot. An edit list accepting the datum's suggestion beside the requirement
  citing it fills its default; one whose accepted or filled lengths that datum would re-base
  (no longer planned, or planned from the datum rather than the face the accepted suggestion
  named: the thumbwheel's 0-13, "5.7 ±0.1 from face 13") is refused, naming them. A declined length
  saved under the shoulder's row by a file saved before this (GRM-05's 2-5) follows its row to the
  end face's (3-5) when the file is opened, and the move is reported.
- **Inspection balloons no longer sit on each other across the part** (the 3D view). Each balloon was
  kept clear only of balloons whose 3D boxes it met and of callouts within a text height of its own
  plane, so a balloon on the plate's bottom face and one on its top face, 4 mm apart, could cover each
  other in the Bottom or Top view (the mounting plate's datum B and 76 balloons overlapped by
  2.2 × 1.5 mm, and two on its Right/Left side faces likewise). A balloon is now placed clear of every
  balloon, text and line drawn on a parallel plane, as seen square to its own plane, at whatever depth;
  when nothing beside its callout is clear it moves up to three steps further out before it would
  cover a text or another balloon (crossing a line is still allowed as a last resort). Known
  limitation: this holds in the axis views; an oblique view (GRM-01's Front-Left preset, a file's saved
  oblique camera) can still show a balloon over a text, as before.

- **Removing a row and answering it again in one Save writes the answer** (#350). The review's
  Remove sends every characteristic number on a stated row; answering the row again and saving
  once sent the fill in the same edit list. The fill was judged against the file before the
  removals: where it planned what the file stated ("h6" on GRM-03's ⌀4 h6) it was taken as
  unchanged and dropped, named in neither `written` nor `not_written`, so the save removed the
  requirements and wrote nothing back. A fill on a row the list takes out whole (every number, or
  the row by id) is now a fill of the gap the removals leave: it is written after them, once,
  under a new number. Removing only part of a row and filling it is still refused, and an answer
  that would be named unchanged on a row the list takes out whole is refused with a reason rather
  than dropped.

- **The panel shows what Save did not write, and why** (#344). The write report's `not_written`
  lines were exposed to hosts as `lastReport` but never shown, so a refusal was silent in the app.
  After Save each line is shown, in the report's own words, as "Not written: …" on the row it
  belongs to (an `answer <id> (…)` line on that question's row; otherwise the feature it names,
  else the feature on its faces); a line for the part or no row is listed above the rows. It stays
  until the next Save. Hosts get the lines as `notWritten` in the review props and from
  `notWrittenOf(report, part)`, and the row from `notWrittenRow`; `waiting` is unchanged.
- **"Hide callouts facing away" is off by default** (#336). The review now shows every callout from any camera, as
  answering a question turns the view to it; a person can still tick the box to hide those facing away. (The revision
  diff's own "Hide far side" is unchanged.)
- **Review notes read as Save writes them** (#338). Before Save, unsaved part answers showed as
  their raw text in the notes block ("Brass CZ121", "ISO 2768-m", "machined", "⌖ tolerances"),
  replacing the worded notes; process and locating, which write no note, were listed too. The
  notes block now keeps the worded notes (marked unsaved) and takes each one's wording from the
  engine's own notes block as the scene carries it, so "SURFACE FINISH Ra 3.2 UNLESS OTHERWISE
  STATED" and "Break sharp edges 0.2 max" read the same before and after Save. Material still
  reads "MATERIAL Brass CZ121" where the file says "MATERIAL: …" (the scene reader does not
  carry the material's wording to the panel yet).
- **View cube labels read correctly** (#338). The cube used BoxGeometry's Y-up texture layout in
  a Z-up scene: BACK and BOTTOM were mirrored, RIGHT and LEFT on their sides. Each face's texture
  is now laid out from outside, sides upright, TOP upright from the front, BOTTOM from below it.
- **Planned general diameters are general dimensions** (#338). Planned diameters under the
  general tolerance (⌀4, ⌀10, ⌀3 on GRM-03) have no question of their own, and were listed under
  "Drawing annotations" as if another tool's; they are no longer, and where the review lists
  general dimensions, clicking one opens its line there.
- **Problems and notes are counted apart** (#338). An info note ("Datum B is not used: …") was
  counted as "1 problem" in the warning style; the chip now reads "1 note" in the info style
  (and "N problems" only for warnings). Clicking either unfolds the row holding the line, scrolls
  to it and focuses it, outlined in the chip's colour.
- **Callouts laid out again out of view are brought into it** (#338). After Save the re-laid
  callouts could sit off-screen if the view had been moved. When a new layout puts a callout
  outside the view, the view is framed again: from the opening view if unmoved, else from the
  person's own direction, only widened to take in the callouts.
- **The 3D view draws the engine's presentation; Specify no longer lays callouts out itself** (#335).
  `drafting-layout.ts` (about 1,650 lines that re-placed every Specify callout, scored in one fixed
  isometric camera) is gone: the view shows haecceity's planes, leaders and dimension ends as the
  scene states them, and after Save the file's own graphics. The file-origin helpers it held
  (`findStepOrigin`, `findStatedOrigin`, `resolveStatedOrigin`) moved to `ui/src/specify/origin.ts`.
  `DrawnGraphic.balloonSlot`, `BalloonSlot`, `BALLOON_SLOT_W/H` and `DrawnPmi.draftingNormalized` are
  deprecated (never set, ignored); `drawnScene`'s signature is unchanged; SpecifyReview's
  `sceneSemantic` prop is ignored. The Best view is the view's own search (no reference camera).
  Placement faults that remain are haecceity's (quiddity#403). Known: the live scene places some
  callouts where Save then writes them elsewhere (the bent bracket's datum C by 74 mm); the
  before/after-Save identity tests are kept as `todo` until the engine places them alike.
- **Edge-on callouts are never drawn.** A graphic whose plane is turned more than 80° from square
  to the view (|normal · view| < 0.17: its text a dash or a line) is hidden whatever "Hide callouts
  facing away" says.
- **View tabs group planes by the way they face only.** haecceity's differing x axes no longer
  split one direction into tabs ("Front 1", "Front 2"); the tab stands up as most of its text reads,
  and counts callouts (a size and its frame on one feature are one), not graphics.
- **No "N×" in a patterned item's drawn text.** The scene put the count before the first text of
  every graphic of a patterned item, so a position frame's first cell read "4× ⌖"; the drawn text
  is now haecceity's, as Save writes it (the saved file's frame and size callout carry no count
  either; the graphic's name still does).
- **A patterned size carries its count once, on the size** (quiddity and haecceity
  v0.7.0-rc.7). haecceity now draws and writes a patterned size with its
  count ("6× ⌀6.6 H11", ISO 129-1, ASME Y14.5 §1.9.5), so Specify no longer prefixes the name
  again ("6× 6×"), and a position frame on a pattern whose size shows the count is no longer
  named with it. With the same release an external thread states its length in words
  ("M3×0.5-6g; 20 THREAD LENGTH", not "↧ 20", a hole's depth symbol) and a knurl is drawn
  ("⌀10 AFTER KNURL; STRAIGHT KNURL P1"); revision reports read these texts.
- **A balloon on a file's callout is never smaller than a fiftieth of the part's diagonal** (a
  written datum symbol's balloon was a dot).

- **A datum feature of size keeps its size at Save** (#339). A general size on a datum's own
  faces (a shaft or turned step that is datum A or B) was left out of the file and reported only
  in `not_written` ("the faces establish a datum and the writer cannot mark a datum feature of
  size"); the review and the preview never showed it, and the approval was stored as decided
  (`no_pmi`). It is now written, on the datum's own feature, and marked like any other Specify
  dimension (docs/pmi-provenance.md); reopening shows the row stated, and saving again with the
  same answers keeps every byte. With defaults this affected 12 parts in the corpus and fixtures
  (GRM-03, GRM-05, string_post, CTC-05 in both forms, the pin and its assembly, the stack, the
  spindles); bores were already written. A file saved before stored that approval as decided:
  it now reopens as an open row, and accepting it writes the size. GRM-03's ⌀5 datum A is a
  committed fixture (`tests/fixtures/parts/GRM-03_thumbwheel_drive_screw.step`).
- **A turned diameter answered with a fit, a thread or a knurl is stated once** (#340). GRM-03's
  ⌀4 answered h6 was written as "⌀4 h6" and a plain General "⌀4" (ISO 2768-m), and its M3 thread
  and straight knurl each had a General ⌀3 / ⌀10 under them. A size answer off a hole was kept
  from the planner, which then planned its own General size on the turned step too. A diameter
  answered, stored or called out on a recognised turned or envelope diameter is now told to the
  planner as specified, so it retires its General size there; an external thread or knurl tells
  it the diameter it sits on the same way. The answer, thread or knurl is still written as before
  and is the only statement of that diameter. An unanswered turned diameter keeps its General
  size. Pinned on GRM-03 before Save, in the file read back and saved again. A file already saved
  by 0.4.0-rc.2 or rc.3 keeps the extra General sizes it states (they are the file's own
  dimensions); remove them in the review to clear them. A knurl the writer cannot state (a
  pattern other than straight or diamond, or a non-standard pitch without its teeth, depth and
  fillet) leaves its step's General size in place.
- **Test renamed** (#319): `location_axes_follow_the_reference_face_after_the_unmeasured_one` is
  `written_dimension_origins_agree_whichever_face_comes_first`; with no planner frame it checks no
  location axis, only that both face orders write the same origins.
- **Test: rows new since an earlier save are numbered after its rows** (#319). Checked, not
  reproduced: a reopened file keeps every stored characteristic number and new rows take numbers
  above them (GRM-02 saved without its curved-end locations, then saved with them: #1–#13 kept,
  the three curved-end rows #14–#16). The material balloon's 12 → 14 in the review came from a
  host without number metadata numbering a file with no PMI in row order, where the plan now has
  two more rows; nothing stored was renumbered.
- **Test: the writer's upgrade of an old intent takes the process the file states** (#319). Fixed
  in rc.2 (the draft limit is the answer's process, else the file's, else machined); now pinned on
  NIST FTC-07 stating cast: an old intent that located its draft faces is upgraded with the 5°
  limit, so none is written along its normal, as the review shows.
- **A change to a stated length reads its tolerance as Call Out does.** "±0.05 mm", with its unit,
  was accepted by Call Out but refused by a change to a stated length ("give a positive ±
  tolerance in millimetres, such as ±0.2"); both now use one reader, so the change writes ±0.05.
  A ± that is not a positive tolerance ("±0 mm") is refused with that reason; before, on a length
  the plan no longer plans, it reported "unchanged" and wrote nothing.
- **Save writes new lengths in the file's own length unit.** An inch part's new dimensions,
  deviations, limits, tolerance zones, thread and knurl values were all written in millimetres
  beside its inch PMI (NIST STEP File Analyzer on CTC-05: "Dimensions use both MM and INCH
  units"). They are now stated in inches (or the file's other unit), converted exactly from the
  millimetre value's text: 101.6 mm is `4.` in, 1.27 mm `0.05`; a value with no exact decimal in
  the unit (a metric 10 mm is 0.3937007874… in) is rounded to 1e-9 of the unit. The questions,
  answers and their values stay in millimetres, and a millimetre part is written as before, byte
  for byte. The feature table, and the `expect` value a change is checked against, show such a
  file's PMI as stated, in its unit (CTC-05's M10 clearance hole `⌀0.421901575 H11`): a host
  comparing row values with millimetre answers must allow for the unit. Re-sending the same
  answers to a saved inch file changes nothing (a general dimension's default is the length the
  file states, compared in millimetres).
- **Default datums follow the datums you choose.** A datum you give on a flat face is kept, and the others are chosen
  around it by the stated rule (B the largest flat face square to A, C the largest square to A and B); a datum whose
  default face you gave to another letter is chosen again, never left empty, and no default takes a face another
  datum was given. On the plate, choosing face 0 for A left C on its default face 0, so Accept all could not be saved
  ("datum_feature.WR1: 2 relationships to a datum"). A datum given as a hole or boss axis leaves the other defaults as
  they were, less any face it took.
- **An analysis from before the dimensioning planner is refused whatever the general tolerance**, with
  "the analysis predates the dimensioning planner and has no general dimensions: analyse the part
  again (specify-pmi analyse STEP)". Before, it was refused only when a general tolerance applied;
  without one it was accepted but proposed no default datums and refused called-out distances with
  the wrong reason ("measure a distance from flat faces").
- **Accept all saves a part whose dimensions are not planned.** Where a face cannot be measured
  the part has no planner frame, and a hole left "general" writes nothing, so Save refused the
  whole list. Such a hole is no longer offered "general": its purpose stays an open gap, with the
  reason ("dimensions not planned: …"), and accepting the other suggestions saves them.
- **Call Out of a planned length writes that dimension, as planned.** It answers the length's own
  question with the tolerance, so Save writes the planned row with its supports and nominal. The
  gramil shaft's 7.4 to its curved end was written as 3.4 (measured again, to the axis), and the
  6.375 from the curved end could not be saved ("measure a distance from flat faces"); both are
  now written as shown. A distance you pick yourself from a curved face is still refused.
- **A change to a stated length the plan no longer plans is written.** The spindle's 3 mm from
  face 10 to 8 (since decision 3 the plan locates 8 from 2.6) changed to ±0.05 reported
  "unchanged" and wrote nothing. It now rewrites the file's own dimension with that tolerance,
  keeping its number; an id with no stated length is refused with why.
- **An answered ± hole location waiting for its measurement datums is still listed.** With only
  datum A chosen, the plate's ±0.1 hole location had no planned row, so the preview showed
  nothing for the answer. It is now listed, not written, naming the datums it awaits (B, C), and
  is planned once they are answered.
- **Saved answers on holes that are now one set keep binding.** Equal through holes are one set
  (one question, like the callout), so answers saved for each hole on its own (cgb217's two M8
  clearance holes, `holes:26` and `holes:28`) are the set's answer when they agree. When they
  differ, or only some of the holes were answered, the set's question is asked again and the
  saved answers are reported with why, rather than left unused.
- **A location to a curved end is asked even where holes open on that end**, and an answered
  position's basic dimensions are only those that locate its holes. GRM-01's shank width (13.55,
  flat to curved side, where its cross holes break out) and thickness (11) were basic dimensions of
  the hole positions, written unasked; they are general dimensions now, the width a row of its own.
- **A suggested general dimension shows its nominal as Save writes it** (six decimal places in mm,
  shortest form): the cast bearing unit's length was offered as 56.8553 but written as 56.855272, so
  the saved file read back another number and approving it again was an edit. Now it reads 56.855272
  before and after Save.
- **Tilted faces on machined, printed and sheet-metal parts are dimensioned; on moulded and cast
  parts faces within 5° are treated as draft.** The dimensioning plan takes its draft limit from the
  part's process (the answer, else the file's, else machined).
- **Thread depths are checked against the depth from the opening face** (#316). A blind hole's
  full-thread limit, its default full thread, its thread drill depth and the depth a question
  quotes now use the depth the plan states and the writer writes (from the surface the hole opens
  on, outside any entry chamfer), not the recognised record's depth below the chamfer: the spindle
  sample's ⌀4.2 hole is 10 deep, so an M5 thread of up to 7.6 mm is accepted (was refused above 6.8).
- **A tapped blind hole under a counterbore, spotface or countersink is drilled from its floor.**
  The thread's drill depth, full-thread limit and the plan's bore depth are quiddity's drilling
  depth (the bore's length plus any entry chamfer, without the recess): CTC-04's counterbored ⌀12
  holes are 20 deep from the counterbore floor, not 40 from the face. Specify now tells the planner
  which holes its threads, or the file's thread callouts, own.
- **Each step of a hole is dimensioned on its own cylinder.** A counterbore's, spotface's, far
  step's or lip's diameter is written on that step's faces, not on the whole hole (LM10UU's ⌀16.4
  recesses on faces 18 and 10, its ⌀11.2 lips on 16 and 12).

- **Equal holes are asked about as one set whatever their length**, as the drawing's callout groups
  them: hole sets are quiddity's (`hole_sets`), so equal through holes of different lengths are
  one question (cgb207's six ⌀10 holes; one more set of two on cgb217 and cgb243).
- **The analysis carries quiddity's datum facts and each face's exact geometry.** `datum_candidates`
  (axis groups, coplanar groups with face areas and recess facts, a turned part's seats) is what the
  default datums are now chosen from, and the picker's coplanar pick selects its groups; each face
  gains `plane` or `axis` (haecceity's exact plane, or axis and radius), from which a called-out
  distance is measured. Additive (analysis schema 1); an analysis without them proposes no default
  datums and measures no called-out distance.
- **A depth starts on the face quiddity names.** The writer anchors a planned depth's start on the
  plan's `start` faces (the surface the hole opens on, with its coplanar faces): on those faces when
  square to the axis, else at the axis point where the axis meets them. A depth that would start on a
  plane the plan does not name is not written, with its reason; a rim or axis start is unchanged.
- **Reopening a file saved by an earlier Specify can ask for locations measured from a curved end**
  (a turned diameter's edge), which were dropped before (#314).
- **A location to a curved end is written at its tangent point** (#314): on the end's faces with
  the point where the part's bound touches its cylinder as supplemental geometry, so it reads back
  as the distance to the tangent, not to the axis (NIST CTC-02's drafted ends: 680 and 75; CTC-03's
  ends; GRM-02's), and a reopened file states the row it was written for. A bound no cylinder
  touches (reached only by inclined faces, as CTC-04's 130.604) is still left to a drawing, and
  Save's report now lists it as not written, with that reason; it is not asked.
- **Depths are written from quiddity's published ends.** Each depth's two ends (the planes bounding
  its stage, else its circular rims, else a point on the axis) come from quiddity, not from the
  writer's own station search; old saved plans with a hole's floor among its carrier faces are
  carried on quiddity's floor-free carriers for that hole.
- **Plane rows and the planned step levels:** a stated location on a step level's plane now reaches
  the planner (which joins its stations, e.g. FTC-09's 0.14 in from 88 to 90), and a General plane
  row on a step level is dropped where the plan itself locates that plane, so a station is not
  baselined twice (CTC-01, CTC-05 and FTC-09 close no chains). A row whose reference, not its
  faces, is the level is retained like one on its faces (gramil's 4.9 keeps face 10 as reference).
- **quiddity's planner locates the step levels; Specify no longer adds them.** `dimensioning::step_levels`
  is deleted: quiddity 0.7.0's plan already gives each recognised step level on every frame axis its
  shoulder location. A station a retained General location already measures is stated to the planner
  as a specified requirement, so the planner's own location there retires and the row keeps its
  reference faces and ID. A hole's counterbore or step floor is no longer a shoulder (its depth
  measures it): CTC-02 loses those plane-to-floor locations, such as `length:planes:146-149`.
- **Saved answers are rebound by quiddity's own unchanged verdict** (#271). `resume` no longer matches
  fingerprints itself: it calls `quiddity::correspondence::correspond` and reads its `verdict`
  (`Unchanged` rebinds through `face_map()`, `Symmetric` holds face answers back as the axisymmetric
  case did, `Changed` takes the changed-geometry path). Fingerprints saved by an earlier quiddity
  (`quiddity-rust/fingerprint/4`) now rebind. quiddity and haecceity are pinned to release tag
  v0.7.0-rc.3 (`=0.7.0-rc.3`). Deleted from `src/resume.rs`: `tolerant_faces_match`,
  `axisymmetric_ambiguous`, `unchanged_correspondence_map` (with `Unchanged`), the same-version
  fingerprint gate, the 0.01 mm `CENTROID_TOLERANCE_MM` and its helpers.
- **On a narrow view the navigation pad no longer overlaps the Show bar**: the pad and part notes lift by the bottom
  block's measured height (`--pmi-lab-bottom-h`, set on `.pmi-lab-view`) instead of fixed offsets that the taller
  phone Show bar outgrew. A view too short for both keeps the pad inside it. Desktop is unchanged.
- **`createCadView`'s tree draws its rows after the view was laid out hidden**: three-cad-viewer's tree draws only the
  rows on screen, and only when told to, so a view made in a hidden tab (zero size) stayed empty when shown. The view
  now redraws the tree after each resize, when its tree box changes size and when its first frame is set up, and no longer folds the tools panel for
  a container that has no width yet.
- **`createCadView` says when three-cad-viewer's stylesheet is missing**: a host of `@draftwright/specify-ui/view` alone
  (which does not load it) got an unstyled tree: no flex column or scroll box, rows with no height, so one empty
  `/Part` node and no `.tv-node-label`. It now logs a `console.error` naming the fix: import `three-cad-viewer/css`
  (or `@draftwright/specify-ui/style.css`) in the host.
- **A fitted hole's position tolerance states its row in a file without stored answers.** A hole whose diameter fits no
  clearance or tap size (⌀8) is planned as a general-purpose hole, which is asked no position, so a file stating `⌀8 H7`
  and `⌖ ⌀0.05 A B C` on it had no `hole.position` row: the tolerance was listed in `file_pmi` and the hole's location
  dimensions shown only on its neighbours' rows. The feature table now takes the file's fit as the hole's function when
  no answer is stored, as it already takes the file's datums, so the row is there and stated. Such a hole whose position the file does not state now
  has an open `hole.position` row, asked like any fitted hole's.
- **Diff: a PMI requirement that changed and was renumbered is one `changed` item.** It was listed twice under the same
  id, once `changed` and once `renumbered` (Markdown calling it "unchanged"), and counted among the numbers changed with
  "requirements unchanged": counterbored through holes' 50 and 40 locations, their support grown and renumbered #13 → #15
  and #14 → #16 by fresh defaults. Each is now one `changed` item whose `reason` names the number change (`support
  changed; characteristic number #13 → #15`); `renumbered` is left for a number change alone.
- **`@draftwright/specify-ui`: `PmiExisting.provenance` and `waitingOf` are public.** An existing item's
  `provenance` (the STEP authorship token, `specify-core:written:v1` when Specify wrote it) is now in the
  `PmiExisting` type, as the engine already sent it; `waitingOf(report, part)` and `WaitingAnswer` are exported from the
  package root and `/host`, so a host reads a write's waiting answers for any part of a `several` save.
- **General-dimension answers follow a moved datum**: a `location:holes:…` or `length:planes:…` answer is keyed by the
  faces it is measured between, so moving datum B from face 1 to face 3 re-planned `location:holes:1-9` as
  `location:holes:3-9`: the old answer was reported "not asked of this part given the other answers" and the new row
  left open (`apply` incomplete), and a row that kept its id (`length:planes:1-3`) refused its answer for naming the old
  datum ("choose 60 ±0.3 from face 1 or none"). A saved answer whose row is gone now follows the one offered row that
  measures the same feature or far plane along the same line, from the new reference (matched by faces; a reference
  plane grown by a coplanar face, `17` to `5.17`, is the same plane), and is written in that row's terms. The engine
  re-keys it: `review` reviews it under the new id and reports the move (`followed`), a file's stored answers are resumed
  under the new id (`resume.followed`), and `useSpecifyHost`'s `externalAnswers` and the worker's review take the move, so
  SpecifyReview shows the new row answered with nothing from the host. An approval that names the old reference on an
  unchanged id is re-expressed. An answer more than one row could take, or one row could take from more than one answer,
  is not guessed: the rows stay open and the old answer is reported with why. The same holds in an edit list that moves
  the datum and approves the table's row.
- **Tests only: the Python oracle is gone, and the corpus is checked by one pass of rules.** The ledger of judged
  differences from specify-core 0.2.x (`tests/fixtures/known_differences/`, `docs/known-differences.md`), the comparison
  sweeps that used it, the exact departure snapshots (`cli_datum_origins.json.gz`, `rule_defaults_oracle.json.gz`), the
  OpenCascade read-back of Rust-written files (`tests/fixtures/cross_engine/`, `examples/write_fixtures.rs`), the capture
  tools and the opt-in live Python checks are removed. Captured analyses, intents and the files 0.2.x wrote remain as
  frozen inputs. The five corpus sweeps (feature-table defaults and rows, the write oracle, resume and planner locations)
  are one test per input file, `tests/corpus_pass.rs`: analyse, write once with an edit list accepting the suggestions,
  analyse again, and check every rule; cgb202 runs on main only (`SPECIFY_CORPUS_MAIN=1`). The mesh checks and the
  reopening of 0.2.x files assert directly. No engine behaviour changes.

- **A datum moved to another face, a hole function changed to another kind, or another material is written**: on a
  file Specify wrote, a `change` of `datum.A` (or B, C) to another face, or of a tapped hole's `hole.function` to a fit,
  was taken out of the edit list as unchanged, so Save wrote nothing and said nothing; so was a `fill` of a material (any
  part setting) other than the one the file states. The check that an answer restates the row counted the file's own
  datums, which its plan keeps and which always match. A datum is now the same only when its faces are the file's (as a
  set); an answer whose requirements the plan cannot write over the file's (a fit over a thread) is not the file's own;
  a setting's fill is the same only as its text, ignoring case (`Steel` for the file's `steel`). Answers that restate the
  file and plan nothing of their own (`general` for a stated plain size, a full thread's depth) are still unchanged.
- **A held change of what the file states is drawn as the change, unsaved**: given an answer to a stated row other than
  the file's value (the file's hole position ⌀0.2 changed to ⌀0.17), the engine's scene (`pmiScene` with a state, and so
  the app's and `useSpecifyHost`'s `drawn`) draws the new requirement as Save writes it, applying the change in memory as
  Save does: planned (status `gap`), with the number Save keeps for it, in the unsaved colour with the colour key; the
  file's item it replaces is not drawn, and what the change keeps (a frame's basic dimensions) stays stated. A change
  Save would refuse draws the file's. It drew the file's ⌀0.2, and the app and host left the stated row's held change
  out of the scene's answers. Covers a tolerance's magnitude, a fit or thread (`hole.function`), a change to none, and
  any other stated row Save can change. After Save the scene is as before: the file's ⌀0.17, stated.

- **`useSpecifyHost({ scene: true })` builds the 3D view's `drawn`**: the hook returns `drawn` and `sceneSemantic` (also in
  `reviewProps`), the PMI the local app draws: the engine's exact scene of the host's answers and the part's held edits,
  Specify's un-asked defaults as "Suggested by Specify", laid out on the annotation planes, rebuilt when the answers or held
  edits change. The code moved from `ui/app` into the package (`sceneStateFor`, `drawnScene`; `SpecifyHost.drawnScene`), and
  the app uses it, so there is one copy. `HostRead` carries the part's `mesh` when the read had it.
- **`"none"` for `part.notes` is no notes**: an edit list's `"none"` (or `[]`) for the part's notes, the shape a host kept a
  "None needed" answer in, is stored as the notes' none, an empty list, on every surface (CLI `write`, WASM `edit`, Python):
  over a file stating notes, a `change` to it removes them and decides the notes none; it was refused ("'none' is not an
  answer to part.notes: expected an ordered list of strings"), as was a `change` to `[]`. The package's `asEngineTakes`
  reads a `'none'` notes answer as `[]` (it made it the one note "none").
- **`useSpecifyHost`'s `externalReview` is the engine's whole review, and a refused review sets `error`**: the hook's
  review (now `SpecifyHost.review(read, stated)`) comes from the file's engine, the worker's `review` with
  `acceptDefaults` (what Save writes: defaults accepted, so `intent.general` lists the general dimensions) and
  `review-given` without, keeping its `intent` (general dimensions, characteristic numbers, anchors) and `problems`
  with the questions and `open` as the screens show them, so a host passes it straight to `SpecifyReview`. It was the
  analysis-only review of the answers alone, whose intent had no general dimensions and no numbers or anchors. A review
  the engine refuses sets `error` to its message (it was swallowed, leaving `ready` false and `error` null).
- **A removal sent again is no edit**: the engine's edit check (and `edit`) treats an `items.remove` of a row the file
  already shows open (a gap, or decided none) or of a characteristic number the file's history retired, and a `clear`
  of a row nothing is stored for, as unchanged and takes it out of the list, as it does a `fill` or `change` restating
  a row; it refused them ("the file states nothing for part.material, so there is nothing to remove"), taking the
  whole list down. An id or number the file never had is still refused. A part setting answered as a list
  (`part.notes` `["deburr", "break edges"]`) is compared with the text the row states for it (`"deburr; break edges"`),
  so the same notes sent again, as a `fill` or a `change`, are unchanged too. `SpecifyHost`'s save and `compose()` drop
  every entry the check reports unchanged (removals, `clear`, `none` as well as `fill` and `change`).
- **Accepting a question Specify has no suggestion for no longer refuses the edit list.** Such an
  `accept_suggestions` entry (a part's material, say) was refused, blocking the rest of the save. It now
  writes nothing, the question stays open, and the write report lists it under `not_written`. An unknown
  id is still refused.
- **A hole's function answer approves the other general sizes on its faces.** A counterbore's diameter
  beside a bore that takes H11 was written only when the function was left "general"; any answered
  `hole.function` (or fit) now approves it under the general tolerance, as accepting the whole intent did.
- **An edit list can set how holes are located and accept the location rows that creates.** An
  `accept_suggestions` entry for a row that exists only once `part.locating` is answered in the same
  list (a hole's location, say) was silently dropped, so the hole stayed open. Such an entry is now
  resolved against the questions the list's own answers ask.
- **A hole's location left "general" in an edit list wrote none of its general dimensions.** Regression
  from the waiting-answers change: `hole.location:<feature> = "general"` was decided but no longer
  counted as that location's answer, so the location dimensions it owns (a hole's distances from the
  datums, a shared offset, a pattern's pitches) stayed unapproved and were not written. The answer now
  approves them, written under the general tolerance, and still writes no ± of its own.
- **`useSpecifyHost` for a host that lists the general dimensions and shows a save's waiting answers**: the hook returns
  `externalAnswers` / `externalReview` (`null` until the feature table is read) and `ready`; `reviewProps.waiting` is the
  last save's waiting entries, and `SpecifyHost` keeps them held after the save (a `saveVia` returns its `report`);
  `statedRows` and `forScreens` take `{ generalDimensions: true }` (the hook's option `generalDimensions` applies it), `forEngine` takes `{ keep }` for ids it would strip; the hook returns `stated`, and `externalAnswers` is the stated values with the host's answers over them.
- **`acceptDefaults` over a file Specify wrote keeps the file's stored choices**: the WASM `acceptDefaults` (and the
  worker's `accept-defaults` op) laid defaults over the caller's answers alone, so a partial answer set took the rule's
  default hole-locating strategy over the file's stored `part.locating`, and answered positions, datum controls and
  runouts the written file has no rows for; the engine then refused the whole composed list. What the file stores is
  now laid under the caller's answers first, as the CLI, `serve` and Python routes already did (ADR P11); the caller's
  own answer still wins.
- **An answer the file already states is no edit, so composing over a file Specify wrote is idempotent**: the engine's
  edit check (and `edit`) now treats a `change` whose value restates what the row states (a datum's faces, a hole's
  `tapped:M5` for the file's thread note, a position's magnitude) as unchanged, as it already did a `fill`; a decided
  none answered with the value it stores no longer becomes a clear and a fill; and `SpecifyHost.compose()`/`save()`
  drop the entries the engine reports unchanged, so a host that re-applies its stored answers (defaults accepted) to
  a written file gets no edit list and `unchanged: true`.
- **Breaking: saving is by edit list everywhere (0.4.0).** The whole-intent writers are removed:
  Rust `api::{write, write_file, write_parts, write_bytes}` and `api::IN_MEMORY` (use
  `writer::apply::{apply, apply_to, apply_parts_to, apply_bytes}`; `writer::write*` stay for a caller
  that builds an intent itself), and `serve`'s `write` of `{analysis, answers[, parts]}`, which is
  refused with a message naming the new form. `serve`'s `write` now takes
  `{step, edits, output[, part]}` (an edit list or a 0.2 answers file), as `specify-pmi write STEP
  EDITS.json -o OUT [--part K]` does. Python `write_parts` keeps its name and now takes edits:
  `write_parts(step, edits: dict[int, dict | str], output) -> dict[int, WriteReport]`, one edit list per
  part (or a 0.2 answers map), applied in part order, all or nothing (`EditsRefused`, its entries named
  `part K: ...`).
- **An analysis of a newer schema is refused.** The analysis JSON's `schema` was written but never
  checked. Anything that reads an analysis back (`specify-pmi questions`, `serve`, Python `questions`,
  `apply`, `preview`, the library's rules) now refuses one newer than this build's (`schema` 1) with an
  error naming the schemas it reads (1 to 1, the oldest accepted being 1). Older ones, and an analysis
  with no `schema`, are read as before.
- **A hole's location left to the general tolerance saves.** `hole.location:<feature> = "general"` (the
  question's default under `part.locating` "± dimensions", so what the editor's accept-defaults sends) was
  refused by `edit` and `write` as writing no requirement. It is now a decided answer, like a size left to
  the general tolerance: no ± is written, the row reads back decided (not an open gap), in edit lists and
  0.2 answers files. A tighter value (`±0.1`) still writes its requirement.
- **An answer that only waits on another answer no longer refuses the save.** A hole left to the
  `general` tolerance before the part states one, and a hole's position or frame before its datums exist,
  are not written: the rest of the list is, the answer stays open, and the write report lists it in a new
  `waiting` field (`[{entry, id, waits_for, message}]`; `write --check`, `checkEdits`, Python's
  `WriteReport.waiting`, the MCP and session `save` report show it; `SpecifyReview` takes an optional
  `waiting` prop and shows "Waits for the general tolerance" / "Waits for datums A, B, C" on the question and
  its row until it is written or answered; the app passes its last save's and keeps the answer pending). A later save with the prerequisite writes it. Edit lists and 0.2 answers files
  follow the one rule; an unknown id, an invalid value, an answer the file contradicts and a malformed
  entry still refuse the whole save.
- **`WorkerClient.acceptDefaults(file, answers)`** returns `answers` with Specify's defaults accepted for the file
  (the worker's `accept-defaults` op, the engine's free `acceptDefaults` on its analysis); a host saves them with
  `edit(file, { edits: accepted })`. Reads only.
- **A saved STEP leaves the engine as bytes, not a JSON number list**: the WASM `IntentEngine.editFile` gives an
  `EditedFile` (`json`: `{written, report, source_sha256}` or the refusal; `bytes()`: a `Uint8Array`), and the UI
  worker's `edit` op uses it and moves the bytes to the page without copying (`Edited.bytes` stays a `Uint8Array`).
  `edit` (JSON, `bytes: number[]`) is unchanged for small files.
- **`@draftwright/specify-ui/helpers` loads under plain Node and carries the host's whole non-DOM surface**: the
  xlsx/zip writer, the diff and PMI-diff functions, `WorkerClient`, `createIntentEngine`, `tolerancingMode`,
  `intentParts`, `intentPart`, `editorDefault` (and the `GdtMode` and `IntentPart` types) and `readCarried`, beside the characteristics and AS9102
  helpers it had. The root entry imports CSS, which Node cannot load. `test/helpers-node.test.mjs` imports the built
  entry in a fresh Node.
- **`useSpecifyHost` (and `SpecifyHost`, from the root entry and `/host`) is the host side of `SpecifyReview` as one piece**: on open it
  reads the file's table and builds the review's props (`stated`, `otherPmi`, `callOutDimension`, `calledOutDimensions`,
  `calledOutNumbers`, `takenKeys`, `oneView`, `lengthUnit`); `save()` composes the host's answers, removals and call-outs into one
  edit list (defaults accepted if asked; `bom.*` only when the table has them; `beforeSave` gets the list), applies it
  with `edit` or the host's own `saveVia`, and reads the saved file again. The local app builds the same props with the same functions.
- **`SpecifyHost` held edits survive a reload**: `heldEdits()` (also on `useSpecifyHost`) returns them as JSON (`HeldEdits`),
  the new `held` option gives them back to the first file the host shows, and `onHeldChange` now passes the `HeldEdits`
  (and fires after a save's rebase). `several` without `saveVia` throws before anything is sent. `HostRead`, `readHost`
  and `readAnalysis` are exported from `/host` and the root entry. `composeAll()` gives what Save would send for every
  part (a list per part with `several`), sending nothing and keeping the held edits, for a host that writes a derived
  file itself. The answers a host gives are composed as a 0.2 answers file writes them: a general dimension's
  value approves it and an empty list is a decision of none, so a save with `acceptDefaults` writes the general
  dimensions and the "none needed" decisions the defaults give.
- **`rematchAnswers` reads schema 1 evidence held outside the STEP** (a saved project's, from the pre-alpha browser
  writer). Its fingerprint keeps the signs of zero and is not reproduced by this kernel; with the same face count it
  is now read as the file's own copy is, answers matched by feature ID with `unverified` saying why, where it held
  every feature and datum answer open. Schemas 2 and 3 were read already.
- **A host can save and rematch with `@draftwright/specify-ui` alone** (no copy of the app's editor code). The
  engine worker gains `edit` (an edit list or a 0.2 answers file applied all or nothing: the new bytes, or every
  refused entry), `rematch` (`rematchAnswers`) and `table`, as typed calls on `WorkerClient`
  (`engine.edit/rematch/table`). The answers-to-edit-list translation moves from `ui/app` into the package as the
  new `@draftwright/specify-ui/edits` entry (`editList`, `answerEdit`, `PendingEdits`, `panelModel`, `statedRows`,
  `tableOf` and the `FeatureTable`, `EditList`, `Pending`, `EditFailure` types); the local app imports it from there.
  `.pmi-lab-pane` now fills its positioned container in the package's own CSS, and StepDiff's page-level
  `html body` rule applies only to a page that holds a diff. The datum-removal confirmation is in the panel
  row, no longer a native dialog. README: "Embedding and saving".
- **`@draftwright/specify-ui`: the "Show in 3D view" bar on a phone, and the General dimensions toggle across Save**.
  On a narrow or touch screen each Show checkbox and its label is a 44px-tall target (they were about 18px); the desktop
  bar is unchanged. A general dimension's ink is governed by "General dimensions" wherever it is drawn: after Save the
  file's own copy can also be listed under an alias item the engine does not mark general, which made it follow
  "In the file" instead, so the view differed before and after Save.
- **Answers saved by a newer Specify are no longer silently dropped.** Stored answers whose schema is newer
  than this version reads (above 3) were treated as absent, so a save could overwrite them. They are now
  reported as a problem (`saved_answers_newer_schema`, from `problems` and so on every open and analyse),
  and every write of that part is refused with a message saying so, to this file or another. Older and
  current schemas behave as before.
- **A panic in the Python bindings is a `specify_pmi.SpecifyError`** (an `Exception`), as quiddity-py does,
  not pyo3's `PanicException`, which `except Exception` does not catch. Every off-GIL binding call is
  guarded. `SpecifyError` is new.
- **`@draftwright/specify-ui/host`: the components without the package's own 3D view**. `SpecifyReview`, `StepDiff` and
  `AssemblyDiffView`, with `view` (a `HostView`) required; nothing in this entry reaches `three-cad-viewer`, so a
  host that draws its own view neither installs nor bundles it. `three-cad-viewer` is now an optional peer
  dependency: a host on the main entry (`.`, `/view`), which is unchanged, installs it itself. The stylesheet
  `three-cad-viewer/css` is now imported by the main entry only, not by `/view`, so the picker and the other `/view`
  helpers bundle without a CSS loader (a host drawing `createCadView` from `/view` imports it itself). `npm run test:package`
  also builds a host on `/host` without `three-cad-viewer`, with Vite and with webpack.
- **Inspection balloons are drawn on the 3D callouts again** (`@draftwright/specify-ui`). Since the unified 3D
  PMI view the numbers only reached the HTML fallback labels, so a callout drawn in its annotation plane
  had none. Every drawn callout that has a characteristic number now carries a balloon (a ring, or a
  stadium for a longer label, with the number) in its own plane, sized from its text height, in the
  callout's colour, turning and hiding with it. The number is the engine's `specify[item].number` from
  `pmiScene`: the file's own, or for an unsaved callout the number Save will write (the writer's
  allocation; the UI allocates none). Callouts Specify lays out keep a fixed balloon slot in the drafting
  layout (so the layout does not depend on the numbers or the "Inspection balloons" switch); the balloon
  touches the callout's frame on the side away from its leader, and a label longer than the slot overflows
  outward. Another tool's callouts are never moved: their balloon stands beside the frame and slides
  until it is clear of dimension, extension and leader lines, text and other balloons. View only; nothing
  is written to the STEP. The Show menu gains "Inspection balloons" (on by default), which also governs the
  numbers on the HTML fallback labels. `DrawnLink.number` and `DrawnGraphic.balloonSlot` are new, optional.
  The characteristics table shows the engine's planned numbers before Save too, marked (amber ring) until
  the file has them. A callout draws amber while its number is one the file does not have yet (Save writes it), the file's own in blue.
- **A suggestion not kept has no number, and every number shown before Save is the one Save writes.**
  Before, the datums Specify suggests were numbered with the call-outs even when they were not kept, so a
  bracket's datums showed 1–3 and its called-out dimensions 4–8, and Save, which writes only what was kept,
  wrote the dimensions as 1–5. `IntentEngine.pmiScene`'s review state takes `suggested`, the questions
  whose answers are shown as suggestions Save does not write: their requirements have no number, and the
  others are numbered by the writer's allocation of the answers without them. The app and the
  characteristics table pass their unkept suggestions, so neither the table nor the 3D view numbers or
  balloons one. Keeping everything numbers as before.
- **A called-out dimension is shown once before Save.** Its drawn callout answers its `extra.N` question,
  so the amber fallback label for the same call-out is no longer drawn beside it, nor the callout listed
  under "Drawing annotations".
- **`pmiScene`'s `specify[item]` overlay gains `written: true`** on a saved requirement the file marks as
  written by Specify (`specify-core:written:v1`). The UI lays such a callout out as Specify lays out an
  unsaved one, so a callout, a datum included, is drawn identically before and after Save (before, Save moved
  some). Optional; `DrawnLink.written` carries it.

### WASM API

- **`review` gains optional `followed: {from, to, value}[]`**, and an analysis's `resume` optional `followed: [old, new][]`
  (as `migrated`): a general dimension's answer taken under its row's new id after its reference moved. The package's
  `IntentReview.followed` (`PmiFollowed`) and `followedAnswers(answers, review)` apply it. No signature changes.
- **`WriteReport` gains optional `waiting: WaitingAnswer[]`** (new `WaitingAnswer { entry, id, waits_for, message }`).
  An answer that only waits on another answer (a hole's position or frame before its datums exist, a hole's
  location before the part states a general tolerance) no longer refuses `edit`/`write`: it is skipped, stays
  open, and is listed here. Unknown ids, invalid values and contradictions still refuse the whole save.
- `IntentEngine.editFile(editsJson, project?, payload?)`: as `edit`, but returns an `EditedFile` whose `json`
  is the outcome without `bytes` (`EditFileResult`) and whose `bytes()` gives the new file as a `Uint8Array`.
  Free it (or `using`) when done. `edit` is unchanged.
- `checkEdits`, `edit` and `editFile`: a `change` entry whose `to` restates what the row states is reported under
  `unchanged` and not written (as a `fill` of it already was). No signature changes.

## 0.3.0 (2026-11-27)

Every package is released at 0.3.0 (see "Lockstep versions").

Read first:

- **`specify-core` still works as a command for all of 0.3.x, and is removed in 0.4.** The Python
  wheel installs a second console script and each release archive a copy of the binary named
  `specify-core`; with cargo, the `specify-core` 0.3.1 forwarder crate provides it. It is the
  same command (`mcp` and exit codes included); it first prints `specify-core is now specify-pmi;
  this alias will be removed in 0.4` to stderr, never stdout.
- **Renamed: specify-core is now specify-pmi.** Every package, the command and the repository:
  the crate and the command are `specify-pmi` (library `specify_pmi`); the WASM crate is
  `specify-pmi-wasm` and its npm package `@draftwright/specify-pmi-wasm` (generated
  `specify_pmi_wasm.js` and `specify_pmi_wasm_bg.wasm`); the Python distribution is
  `specify-pmi` and its module `specify_pmi`; the release assets are `specify-pmi-<target>…`;
  the repository is `pzfreo/specify-pmi` (GitHub redirects the old links).
  `@draftwright/specify-ui` keeps its name. The old names get forwarding releases that
  re-export the new ones. The `SPECIFY_CORE` test variable that names the command's
  binary is now `SPECIFY_PMI`; `SPECIFY_CORE` is still read for one release. Nothing in the
  files changes: `_specify` in STEP, the edit lists and session `api` 2 are as before.
  Entries below keep the names they were written under.
- **The app and engine ship inside the command** ([ADR P12](https://github.com/pzfreo/draftwright-project/blob/main/adr/P12-specify-ships-whole.md)):
  the release binaries, the Python wheels and the crates.io crate carry the Specify app and its
  WASM engine (about 6 MB more), and `open` and MCP `show` serve them from the binary. Nothing is
  downloaded or cached, the page works offline from the first run, and the app, the engine and
  the command are always one version. `--app`/`SPECIFY_APP_DIR` and `--wasm`/`SPECIFY_WASM_DIR`
  still override, and an `--app`'s session `api` is still checked.
- **specify-ui moved into this repository,** under `ui/`, with its history: the React components
  (`@draftwright/specify-ui`) and the local app that `open` and MCP `show` serve. Package names are
  unchanged: `specify-core` (crates.io, PyPI), `@draftwright/specify-core-wasm` and
  `@draftwright/specify-ui` (npm). pzfreo/specify-ui is to be archived (kept, so 0.2.1 can still download its app); its changes up to 0.2.0 are in
  its own history and release notes.
- **The file is the only copy** ([ADR P11](https://github.com/pzfreo/draftwright-project/blob/main/adr/P11-the-file-is-the-only-copy.md)):
  a file's PMI is the state, whoever wrote it (docs/answers.md, "Reopening a file").
  - `analyse` adds the feature table, `table: {rows, file_pmi, decided_none}`: each
    feature-and-kind `stated`, `gap` (with Specify's suggestion) or `decided_none`. Only gaps are
    asked.
  - `existing` is the file's whole PMI, Specify's own included (before, a reopened file's
    `existing` left out what its stored answers explained), each item with its full `text`.
  - **Removed:** conflicts (`resume.conflicts`, `review`'s and MCP `open`/`questions`'
    `conflicts`, `kind: "conflict"`), `keep` (MCP `answer`'s `keep`, `_specify.keep`),
    `resume.foreign` and `resume.present`. What the file states stands; changing it is an
    explicit edit.
  - **Storage:** only answers that leave no PMI behind are stored in the file: decided none,
    choices that are not requirements, and general sizes deliberately omitted on datum faces
    (the payload's `no_pmi`, `_specify.no_pmi` among resumed answers). Unfulfilled approvals
    are reported and their rows stay open. An answer that wrote PMI is
    not stored; the file states it. A file saved by 0.2.x reopens with its other stored answers
    ignored (the file states them) and is stored the new way on the next save.
- **Lockstep versions.** Every package is released together at one version: 0.3.0 is the next for
  all of them, so `@draftwright/specify-ui` goes from 0.2.0 to 0.3.0 (there is no specify-ui
  0.2.1). `@draftwright/specify-ui` X depends on `@draftwright/specify-core-wasm` X exactly.

### Added

- **`specify-core open` without a file** (docs/open.md): starts the local app empty with a drop
  target and file picker accepting `.step`, `.stp`, `.step.gz` and `.stp.gz`. Dropping or choosing
  a file uploads its bytes to the local server (`POST <token>/open`, same-origin, 64 MiB limit) and
  opens the same review; Save writes `<stem>.specified.step` (then `-2`, `-3`, …; updating only
  this session's copy, never overwriting any other file) in the working directory where `open` was
  started, shown in `saveTarget`. `--in-place` still requires a file on the command line.
- **The ids are a contract** (docs/ids.md): the part-level ids (`part.material`, `datum.<letter>`,
  `bom.*`, `extra.<name>`, …), the requirement kinds (`hole.position`, `diameter.fit`, …) and the
  added requirement kinds, and measurement ids `length:planes:*` and `location:holes:*`,
  are listed and promised stable; a feature id is a kind and the faces
  it is on, and its face numbers hold for one revision only. `tests/ids_contract.rs` fails when
  the code's ids and the doc's lists differ. The lists are one source each in the code
  (`input::PART_NAMES`, `FEATURE_KINDS`, `DATUM_LETTERS`, `DATUM_CONTROLS`, `bom::KEYS`, public
  but hidden from the docs, for the test). No behaviour change. The file's other PMI items'
  ids, `file_pmi:#<entity>` (the edit list's `{"id": …}` removal), are documented there too:
  the prefix is in the contract, the entity number holds while the file is saved in place.
- What the file states reads back whole (ADR P11): each `existing` item, and each feature-table
  requirement, has its full notation, `text` (`⌀3.3 H11`, `⌖ ⌀0.3Ⓜ A`, `M2×0.4-6H ↧ 2`), so a
  stated row reads `⌀3.3 H11`, not `Size_Diameter 3.3`; optional structured fields by the
  planner's names (a size's `fit`, with its ISO 286 deviations; a tolerance's `diametral`,
  `zone`, `mmc`, `modifiers`; a thread's `designation`, `spec`, `pitch`, `class`, `hand`,
  depths; a knurl's parameters; a finish's `finish`); and `text_only: true` where the item
  states something those fields don't hold (a datum reference's Ⓜ, a projected zone ...). Also
  in Python's `ExistingPmi` (`text`, `text_only`, `fields`). docs/answers.md, "What the file
  states, read back whole".
- **A general tolerance given as a block** (#228; docs/questions.md): `part.general_tolerance`
  takes a title block's lines in one line of text, for example `.XX ±.01, .XXX ±.005, fractions
  ±1/64, angles ±1°`, shown back as `.XX ±.01 · .XXX ±.005 · ±1/64 · angles ±1°`. The decimal-place
  lines are written as AP242's default tolerance table in the unit stated (inch notation means
  inches; never converted), fractions and angles in the general tolerance note beside it, and
  nothing else: no ISO class, no dimension. Reopening shows the table as stated, whoever wrote it.
  A different general tolerance in an intent is still refused when the file states one; only an
  explicit change (`writer::write_bytes_changing_general_tolerance`, for the edit list's
  `change`) replaces it, every other entity byte for byte. `none` is now an answer for `part.general_tolerance` and
  `part.surface_finish` (decided none: nothing written, the decision stored).
- `@draftwright/specify-ui`: a `HostView` interface (ui/docs/host-view.md, specify-core #222) so a host can
  draw the 3D view. `StepDiff` and `SpecifyReview` take an optional `view` prop; without one they use
  today's view, now the interface's default implementation. Faces are identified by STEP entity
  (MapShapes order only for solid-only parts), with a check on load. Labels and drawn PMI stay on the
  default view for now. StepDiff now reports the nearest face under the pointer, since a host reports
  only that; known gap: StepDiff runs no load check yet.
  On a host's view the comparison's callouts are the host's to draw: `HostView.showCallouts` (optional)
  is handed the whole list (each callout's status, colour, graphics and planes) whenever it changes,
  and a host's pointer events carry `callout: id`. The assembly comparison takes the `view` too: its
  parts coloured with `styleFaces`, removed ones given as meshes, clicks opening a part.
  Fixed after 0.3.0-rc.2: the assembly stayed on the host's view while a part was open (its colours and
  its clicks) and All parts did not bring the other parts back; a removed part opened as whichever new
  part has its index; see-through stayed on after leaving a part.
- The review's general dimensions: one the file states with its nominal alone has Call Out too. It
  is toleranced in place (its feature-and-kind changed, `change {"length:…": {"to": "±t"}}`), not
  added beside the one the file states.
- `carry OLD NEW -o OUT` (and the MCP tool `carry`) copies an annotated revision's requirements
  onto a new revision, file to file (ADR P11, docs/carry.md). Each feature-and-kind OLD states
  fills NEW's gap through the in-place writer, all or nothing; NEW's own requirements stand,
  with differences reported; one on a feature that moved or changed size is listed to check;
  one not found or ambiguous, one citing a datum that is not carried, one the new geometry
  cannot take, and anything Specify does not understand, is reported not carried with its kind
  and faces; datums are matched by their faces. NEW's own numbering and BOM values stand. The
  report starts with the counts (carried, not carried, to check) and a verdict as `diff`'s:
  `decide` whenever anything is not carried or is to check. Decided-none, characteristic numbers (with their retired numbers)
  and, in an assembly, BOM item numbers and answers carry too: what `diff`'s answers carried
  before 0.3.0. New features with nothing stated are listed as information. In an assembly,
  each matched part's own requirements carry too, through the in-place writer on that part
  (every other part keeps its bytes), each entry naming its part. Not yet: `--base`, WASM and
  Python.
- `diff` lists, for information, the features new in this revision that the new file's PMI states
  nothing on: "New in this revision with nothing stated: Ø7 × 10 through hole." in the Markdown
  report (and so on the diff page and in MCP's `markdown`), and `new_unstated: [{feature, what}]`
  in `report.json` (left out when empty). It never changes the verdict or `check`.

- The edit list (`src/edits.rs`, proposal specify-0.3.0 use case 7): `{fill, change, items:
  {change, remove}, none, accept_suggestions}`, parsed with every malformed part named by its
  path, and validated all or nothing against the file's state (a differing fill, a stale
  `expect`, an unknown id or number, an unsupported item change, contradictory entries). A 0.2
  answers file is read as fills plus nones. `write STEP EDITS.json --check` validates and writes
  nothing; so do MCP `check`, WASM `checkEdits` and Python `api.check_edits`, against the file.
- Saving edits in place (proposal specify-0.3.0 use cases 3, 4 and 7; ADR P11):
  `write STEP EDITS.json -o OUT` applies an edit list all or nothing, and `--check` now checks it
  against the file's feature table. A save touches only what the list names: every other
  requirement keeps its bytes and its number, whoever wrote it, and a rules change never alters a
  file. A change keeps the number when only its limits change; a different measurement gets a new
  number and the old one is retired; a removed requirement's number is retired; retired numbers
  are never reused. Only decided-none (and how holes are located) and the number history are
  stored. A fill writes only its own row (filling the general tolerance writes its class, not
  the planner's dimensions for other features). A change never adds a location beside one its
  row shares with another feature: such a change is refused, naming it. A change to none takes
  the frame with the basic dimensions only it used. `--check` applies the list in memory, so it
  refuses exactly what `write` would. Every numbered requirement is in the feature table (a
  finish on the whole part on `part.surface_finish`), so any can be removed by number. After
  `session::save_edits`, the session works on the file saved: a later save keeps the edits. Rust: `writer::apply::{apply, apply_bytes, check}`, `session::save_edits`. Not yet:
  changing one requirement by its number (`items.change`).
- Edits in place on a part of an assembly (Paul, 2026-11-21; as 0.2's `write` could):
  `write STEP EDITS.json --part K -o OUT` (and `--check --part K`), `session::save_part_edits`,
  and `writer::apply::apply_bytes`'s `part` apply a list to one part of a file of several
  parts, or of a part placed more than once, with the same rules as a file of one part. A part
  placed twice is edited once, as its definition. Every other part, placement and instance,
  their PMI and stored answers, keep their bytes (decision D3), and the save refuses rather
  than change them; characteristic numbers are each part's own.
- Removal without a number: `items.remove` also takes `{"id": "<stated row>"}` (every
  requirement stating it that no other feature's row shares; `part.material`, a requirement
  with no number) and `{"id": "file_pmi:#<entity>"}`, an item of the file's other PMI. The
  feature table gives each file-PMI item that id (`file_pmi[].id`), from the STEP entity its
  number is (or would be) on, so it stays the same while the file is saved in place. A removal
  retires the removed items' numbers, as one by number does.
- A change keeps what it does not touch: a changed tolerance keeps the file's zone form and
  modifiers (`⌖ ⌀0.3Ⓜ A` changed to 0.2 is `⌖ ⌀0.2Ⓜ A`), and `change` also takes a value field
  by field, `"to": {"value": 3.4}` (a tolerance's value, or a fitted size's nominal: `⌀3.3 H11`
  becomes `⌀3.4 H11`, the class kept, no deviations in its place). A requirement whose text
  holds what no field does (`text_only`) is refused a change, with the reason, rather than
  replanned without those parts. A tolerance row's stated value in the fill form is its
  magnitude alone (`0.3` for `⌖ ⌀0.3Ⓜ A`).

### Changed

- **Single 3D PMI view** (`@draftwright/specify-ui` and the local app): replaces the `View PMI`
  (`Semantic` / `Graphical` / `Both`) switch everywhere with one 3D annotation-plane PMI view.
  File-native CAD graphics stay untouched on their recorded annotation planes in dark blueprint
  blue (`#0c36c0`), while Specify-created callouts lay out on part-axis-aligned 3D annotation
  planes with feature-attached datums, rim-attached single-leader hole stacks, and
  feature-touching extension lines so the view is identical before and after **Save**. Parts open
  from their saved MBD view or computed **Best view** with solid shading (default transparency 0),
  draw a small RGB `x`/`y`/`z` origin triad when the file states an origin, show pending unsaved
  callouts and notes in burnt amber (`#b84a00`) with a compact bottom-center key (`— Unsaved` /
  `— In file`) instead of floating pills, and omit gap markers on rows routinely defaulted or
  decided `general` or `none`.
- The review says each length's unit: what is suggested, measured or typed is mm (typing boxes say so);
  what the file states is in the unit it was written in, told from its value, or says none where that
  cannot be told. The panel says "Units: mm" or "File in inches · Specify works in mm"; an inch file's
  feature names say mm. Nothing is written differently: a tolerance typed on an inch file was, and is,
  millimetres. Not labelled: callouts drawn on the model, edge notes ("Break 0.2"), stated thread depths.
- The inspection files (CSV, AS9102) made from a saved STEP say their units: the text in the unit it was
  written in ("(0.75) in from left face"), the numbers in mm, degrees or µm as a new last CSV column,
  `Unit`, says; AS9102 limits say mm. Float noise is rounded away. A legacy host's preview files are unchanged.
- A part that is wholly one recognised sheet-metal body with a bend suggests `sheet metal` as its process
  (docs/process.md), unless its material suggests printing; before, `machined`. Marked `check`. As a
  default it is taken with every other default, so accepting all of them on such a part gives sheet
  metal's: no surface finish, edges `Deburr only`, ± dimensions. Recorded expectations change for
  sm-hanger, cgb245 and NIST CTC-03 only; answering `machined` there gives the rules as before.
- **Quiddity 0.6.0.** Bumped `quiddity` and `haecceity` to `v0.6.0` (haecceity's own Part 21 types and step-io 0.4.0; meshes follow the STEP-selected boundary, quiddity #349, so `cgb207_torus_dense_deviation` runs again). Internal only: no behaviour change for users.
- **Quiddity 0.5.6.** Bumped `quiddity` and `haecceity` to `v0.5.6` (tangent fillet chains and radius groups, sheet-metal flange bounds, and STEP-selected boundary face integrals; grouped fillet rows remain planned for 0.3.2).
- **Saved answers use Quiddity's own fingerprints (schema 3) and are never dropped silently.**
  - New saves always write stored-answer schema 3 carrying Quiddity's versioned `geometry` fingerprints (`fingerprint_version`, `scale`, `features`, `faces`) instead of Specify's own 0.001 mm rounded-centroid SHA-256 hash (`faces`). Unique authored `f:` names keep `face_names` (all-named parts use `face_names` alone).
  - Reading schema 3 checks exact match first, then rebinds unchanged parts through `quiddity::correspondence::correspond` when versions match, then falls back to tolerant same-order recovery (same face count, surface kinds in order, centroids and surface parameters within 0.01 mm, including across `fingerprint_version` bumps).
  - Legacy schema 1 and 2 payloads stay readable (with pre-#317 projected-boundary recovery for files like `cgb217` whose centroids shifted when haecceity 0.5.6 switched public `face_moments` to STEP master pcurves) and rewrite as schema 3 on the next save.
  - When stored answers in a STEP file do not match and cannot be recovered, Specify never drops them silently: `analysis.resume_warning`, CLI/serve/MCP warnings, and review `problems` (`code: "saved_answers_not_reused"`, shown in `SpecifyReview`'s problem banner) report `"Saved answers in this file were not reused: the part has changed since they were saved"`.
- **Quiddity 0.5.5.** Published step levels on every part axis get plane-to-plane length rows.
  Independent plane lengths keep their rows. Stated locations on retired levels appear under
  **Other PMI in the file** when they match no measured row. A stated length on tilted planes
  stays on its matching row. Change its tolerance with `"to": "±0.2"` and the row value as
  `expect`. The edit preserves the nominal length and both supports.
  Faces that only support another feature, such as a round boss cap, get no rows of their own.
  Fillets are unchanged from 0.2 and use the general tolerance. Grouped fillet rows come with
  quiddity 0.5.6 radius groups (Paul, 2026-11-22).

- **`write` can save with open gaps** (#228, ADR P11). A successful edit list writes
  the requested requirements and lists the remaining gaps under `missing`.
- **`pmiScene` item ids changed** (ADR P11, D3): a planned dimension's id no longer says how it
  was stated. `planner:specified:dim:…` and `planner:answered:dim:…` are now `planner:dim:…`, and
  the `planner:stored:dim:…:{nominal}:{tolerance}` form read from a file loses its stored mark and
  its nominal and tolerance (`planner:dim:…`), so one requirement has one id from preview to the
  written file, whatever its value. **Hosts that pair callouts with rows by these ids must update
  them.**
- **An answer to a question Specify doesn't ask is never dropped silently** (decision D11,
  #126). In a file's stored answers (an older file), one whose question is not asked given the
  other stored answers, or a stored "none" where the file now states the requirement, is reported
  once on reopening and left out of the resumed answers, as a stored answer whose requirement is
  gone already was: each is listed in the analysis's new `resume.dropped_answers` (`id`, `value`,
  `reason`) and named in a warning, and the next save lists it in `not_written` and does not store
  it again. In answers given now, an id that names nothing the part has (a feature it does not
  have, or a kind that feature's family has no question of) refuses the whole list, named with
  its reason (`Invalid answers: hole.position:holes:999: unknown feature holes:999`), in the
  rules (`questions`, `apply`, `preview`, `review`) and the writer; before, the rules ignored it.
  An answer to a real question that is merely not asked now is reported in `not_written` as
  before, and is no longer stored (docs/answers.md).
- **A hole is located per direction** (decision D8): a location dimension locates, along the
  axis it measures, the holes on its located side and every other hole on the same line from
  the same reference; its reference side locates nothing. A hole's location row is stated when
  every direction is located, otherwise a gap whose `missing` lists the directions left; its
  suggestion then adds only those (no position tolerance, no second location in a located
  direction). A datum hole is not asked its location in the directions it is the origin of
  (docs/answers.md).
- **A general-tolerance answer writes only its note** (ADR P9, decision D1): approving "ISO
  2768-m" no longer writes the general tolerance's dimensions (every feature's size and
  location, nominal only) as a side effect. Each is written when its own question is approved
  (`hole.function`/`diameter.fit` for a size, `hole.position`/`hole.location` for a hole's
  location); until then the feature table keeps those rows as gaps with their suggestions.
- **General dimensions have rows** (Paul, 2026-11-21). Plane lengths and hole locations
  without an owning question appear as optional gaps with suggestions such as `14 ±0.2 from B`.
  Approve a row individually or name multiple rows in `accept_suggestions`.
  Answer `none` to record that the dimension is unnecessary. Measurements already in the file
  show as stated.
- **The local app's review panel** (proposal specify-0.3.0 piece 7; draftwright-project
  proposals/specify-panel.md, accepted with its mock-up). The page lists the part's features from the
  file's feature table, each kind of requirement stated, a gap (with its suggestion as a chip) or
  decided none, and "Other PMI in the file" last. Stated rows have a pencil and a bin, matching and
  uncoloured; change opens one line with the current value first; the bin asks once, in red, and says
  the number is retired. A gap offers Add (pre-filled) and None needed; a decided none offers Undo
  (`clear`). "Other PMI" rows have remove only. Edits are listed in a bar at the bottom and written
  together by Save, as one edit list, all or nothing, or dropped by Discard; each is checked against
  the file (with those already listed) before it joins the bar. Only unsaved edits are highlighted;
  nothing says who wrote a requirement. The general tolerance's line is a row editor (#228): a class,
  or a block of decimal places and their tolerances, an angles line and a note line, written as one
  line of text (`.XX ±.01, .XXX ±.005, angles ±1°`). The part picker opens assembly parts for
  editing and keeps pending edits in one bar, with each entry named for its part. A refused
  None needed explains why on its row. A queued removal can be undone on its row. Notes have
  separate lines. Agent answers can fill gaps. A different answer to a stated row shows a
  discardable refusal with the explicit guarded change to make. Only a staged `change` with
  `to` and `expect` becomes a savable change draft.
  The bar marks when a local edit replaces an agent's answer. **Add all suggestions** queues
  suggestions for the selected part. Save applies the pending edits together, and Undo or
  Discard drops working edits without writing.
  Removed from the app: the questions list and the Answers (JSON) export; the 3D view now
  draws the file's PMI only. Values read as drawn ("⌖ 0.2 A"). Every stated row has the bin; a removal
  sends the numbers, or `{"id": …}` in `items.remove` for a requirement without one. Save with nothing listed says "Nothing to
  save." and writes nothing. `SpecifyReview` no longer says "from the file" (datum chips, stated part
  settings) and its Show menu's "PMI from the file" is "Requirements": origin is never shown.
  `@draftwright/specify-ui`'s worker gains a `check-edits` operation (WASM `checkEdits`). Plane
  lengths appear under “The part”, and hole locations appear with the feature they locate.
- **Saving is an edit list everywhere** (proposal specify-0.3.0 piece 6, ADR P11): the page, MCP,
  WASM and Python apply an edit list to the file, all or nothing, as `write STEP EDITS.json` does.
  Writing a whole intent from answers is gone from them.
  - **Page contract, session `api` 2** (docs/open.md): `POST save` accepts `{rev, edits}`
    or `{rev, partEdits: [{part, edits}, …]}`. Batch save stages each part and commits the
    file once. A refusal names the part and entry (422), a malformed list returns 400,
    and a stale revision returns 409. Save includes working edits. `POST discard` clears
    one or all working edits. The session holds its lock from the final revision check
    through commit.
  - **MCP:** `check` and `save` accept an edit list for the opened part or a batch in
    `partEdits`. Both combine working answers with explicit edits. `discard` drops working
    answers and refusals without writing. `open` and a successful save return the current
    file's table. Reopening the original after a copy save starts without the saved drafts.
    Another copy requires an edit. Use `check` with `stage: true` to draft explicit changes.
    `write_pmi` and `save`'s `accept_defaults` are removed.
  - **Python:** `api.write(step, edits, output)` applies an edit list (`EditsRefused`, a
    `ValueError` with `failures`, when any entry cannot be applied), and `api.check_edits(step,
    edits)` checks one; the report adds `retired` and `unchanged`. `write(step, intent, output,
    answers=)` was replaced by the edit-list signature.
  - The edit list gains `clear`: it takes back a stored decision that leaves no PMI (a decided
    none, a stored choice), never PMI. A fill of `extra.<name>` adds that requirement, as a 0.2
    answer did; one the file already states is a no-op with the same spec and refused with
    another (remove it by number in the same list to replace it). A 0.2 answers file whose evidence is from another revision is refused as stale
    (`_specify.evidence`), as 0.2's write refused it. MCP `check` refuses as `save` does while
    the session holds unsaved answers.
  - An edit list may fill a choice that is not a requirement and has no feature-table row (how
    holes are located, `part.locating`), checked against its options, or decide it none where
    none is an option; it is stored beside the PMI, and the planner reads it for the rest of the
    list.
  - A part of an assembly is edited through WASM as through `write --part`: `IntentEngine.openPart`
    then `edit`. Its BOM goes in the same list: `fill` of `bom.<field>`, or `accept_suggestions`
    of `bom.<field>` for the BOM's suggestion (what `writePmi`'s `bom` argument did); the BOM is
    appended and every part numbered. A `bom.*` entry on a file with no assembly is refused
    (`bom_no_assembly`).
  - An edit list approves general dimensions through their rows. A thread written without a
    callout reads, in the PMI scene, as its manufacturing data does (`M4×0.7-6H THRU`).
  - Rust: `session::save` (answers) and its approvals are gone; `session::save_edits` takes the
    `rev` the caller saw and refuses a list as `SaveError::Edits(failures)`; `session::check_edits`.

- **`diff` reads only the PMI in the two files** ([ADR P11](https://github.com/pzfreo/draftwright-project/blob/main/adr/P11-the-file-is-the-only-copy.md),
  0.3.0 use case 6): reviewing a requirement change is `specify-core diff OLD NEW` between two
  annotated files. It lists requirements added, removed and changed per feature, with their
  characteristic numbers, and the new file's requirements on a feature that moved or changed
  size, to check. Each file is read alone, whoever wrote it: stored answers are never read to
  compare, so the same requirements pair the same way with or without them (items keep their
  `pmiScene` ids and statuses). A change of limits on the same feature and kind
  is `changed` with both values and the same number; a different measurement is one removed
  and another added, also when the last-resort pairing by kind would have joined them; a datum
  relettered on the same faces is `changed`. The geometric matching, the picture and the
  Markdown report are as before.
  - **Removed:** `diff --answers` and the `answers.json` that `diff` wrote; `open --diff`'s
    `--answers` and its default of carrying the answers stored in OLD (the session is NEW's own);
    MCP `open`'s `old_answers` and `diff`'s `doc` and `answers`; Python `api.diff`'s `answers`;
    the report's `answers`, `migrated`, `unresolved`, `questions` and `problems`, and the
    deprecated `pmi.stored`, `pmi.existing`, `pmi.existing_count`, `pmi.answers_from` and
    `pmi.new_stored`; the `problems` verdict. `check` rows are now `{number, id, requirement,
    feature, changes}`. The `_specify_characteristic_numbers` and `_specify_bom` answer
    transports, which only `diff` produced, are no longer produced (the writer still accepts
    them); carrying requirements and numbers to a new revision is for `carry`.
  - The STEP diff action no longer reads `<part>.answers.json` sidecars or reports them stale.
- `open` and MCP `show` no longer download anything: the first-run download of the app and
  engine, its cache (`app/` and `wasm/` under the user cache directory, which can be deleted) and
  `app.lock.json` (the pin of a specify-ui release) are gone, and with them the `ureq`, `tar`,
  `dirs` and `tempfile` dependencies. `build.rs` builds in the app from `ui/dist-app` (of the same
  version) and the engine from the wasm-pack `pkg/`, gzipped, under the default `bundled-app`
  feature; a build without them still compiles, and its `open` asks for `--app` (or points to
  `pip install specify-core`). With `--app` and no `--wasm`, an app without its own `wasm/` is
  served the built-in engine. See docs/open.md.
- One `v*` release builds the engine, the command line, the WASM, the Python package and the UI.
  The command line (cli.yml), the wheels and sdist (python.yml) and the crate (crates.yml) each
  build the app and WASM first (bundle.yml) and carry them; each binary and wheel is checked to
  serve its built-in app with no network (tools/open_smoke.py), the crate takes them while it
  stays under crates.io's 10 MB (about 6.8 MB for 0.3.0), and release.yml tests the app against the
  command with the app built in. No app archive is attached to the release; the command-line
  archives carry a build provenance attestation instead. release.yml publishes
  `@draftwright/specify-ui` (environment `npm`) after its engine.
- The UI builds and tests against the in-repo WASM build (`file:../crates/specify-core-wasm/pkg`)
  and command (`target/release/specify-core`); its `engines.lock.json` (the WASM and command pins)
  is gone.
- CI filters pull requests by path: a change only under `ui/` skips the Rust jobs, one that does
  not touch `ui/` or a shared file skips the UI jobs. Main and releases run everything. `ci-ok` is
  the one check to require.
- `pmiScene` statuses are the feature table's states (ADR P11, D3): `stated` (the file has the
  item, whoever wrote it), `gap` (planned for an open gap in a preview) or `decided_none`, in
  place of `answered` / `default` / `general` / `existing`. The `origin` field is gone; a dimension
  the general tolerance governs has `general: true`. Item ids no longer say how a requirement was
  stated (`planner:dim:hole:9/bore.diameter`, not `planner:specified:…`), and a Specify-written
  file names its numbered requirements as the preview did, so an item keeps its id from preview
  to file. The UI draws stated items as the file's PMI and gaps as Specify's.
- A value read from the file is labelled `file`, whoever wrote it (ADR P11, D5a): the BOM's
  material source and the process attribute's source (`analysis.process`, `process::of`,
  `process::read`) no longer say `answered` for a value Specify wrote. An accepted, marked process
  suggestion still reads as `default`.

- A saved answer with no requirement for it in the file now warns "saved answer {id} ({value}): no
  requirement for this answer in the file; the question is open again", once per answer (ADR
  P11, D6).
- The reviewed WASM size ceiling is raised from 16,500,000 to **17,000,000** bytes (approved by Paul,
  2026-11-22, for the 0.3.0 feature set), after the integrated 0.3.0 stack measured 16,568,361 bytes.
  Raised again to **18,000,000** bytes (approved by Paul, 2026-11-24) at 0.3.0-rc.2, which measured
  16,988,345 bytes on Linux CI, 11,655 under 17,000,000. Raised again to **20,000,000** bytes
  (approved by Paul, 2026-11-27) for Quiddity 0.6.0 and the Save read cache, which together
  measured 17,923,913 bytes, 76,087 under 18,000,000.

### Removed

- The command-line whole-intent writer. Use
  `write STEP EDITS.json` and name any suggestions to accept in `accept_suggestions`.

- **Answers export** ([ADR P11](https://github.com/pzfreo/draftwright-project/blob/main/adr/P11-the-file-is-the-only-copy.md):
  no export of answers as a record; the file is the only copy): CLI `questions
  --resolve-defaults` and its approval-file option, serve `export_answers`, MCP
  `export_answers`, Rust `api::export_answers` (with `api::Exported` and
  `api::APPROVALS_FORM`), Python `api.export_answers` and WASM `exportAnswers`. Answer files
  written earlier are still read (`--answers`, `write`, `answers_file`).

### WASM API

- Renamed with the package: the npm package is `@draftwright/specify-pmi-wasm` and the generated
  module is `specify_pmi_wasm.js` (`specify_pmi_wasm_bg.wasm`, `specify_pmi_wasm.d.ts`). Import from
  the new names; the exports are otherwise unchanged.
- `IntentEngine.edit(editsJson, project?, payload?)`: an edit list (or a 0.2 answers file)
  applied to the file in memory, all or nothing: `{written: true, bytes, report, source_sha256}`
  (the report with `retired` and `unchanged`), or `{written: false, failures, message}` naming
  every entry that cannot be applied. A part opened with `openPart` is edited in the original
  assembly. Open the returned bytes before the next edit. Optional `project` or `payload`
  replaces the value stored under that name and retains the original part record.
- `IntentEngine.checkEdits(editsJson)`: the list checked against the file, as `write --check`
  checks it without writing.
- `IntentEngine.table()`: the feature table, `{rows, file_pmi, decided_none}`.
- Removed (Specify 0.3.0, "What goes away"): `IntentEngine.writePmi` (writing a whole intent; use
  `edit`), `IntentEngine.acceptDefaults` (the free `acceptDefaults(analysis, answers)` stays, for
  previews). `rematchAnswers` stays: the editor matches the answers its project keeps to the
  part with it.
- `diff(oldName, oldBytes, newName, newBytes, title, scenes?)`: the unused fifth argument
  (`_answers`) is removed.

- `exportAnswers(answers, approved?)` is removed: there is no export of answers as a record
  (ADR P11).
- `AnswerEvidence.faces` is now optional (`faces?: string`): schema 3 evidence stores Quiddity's
  versioned `geometry` fingerprints (and/or `face_names`) instead of Specify's legacy `faces` hash.

### Fixed

- Saving is faster: each file's PMI is read once per save, an edit that removes nothing is not
  re-analysed, and an assembly's parts are analysed from one load. A two-part assembly save
  took 36.7 s and now takes 21.9 s on one machine; a single part, 0.63 s and now 0.43 s. The
  saved file is byte-for-byte the same.
- `open` and MCP `show`: only a request with the right `Host` and token counts as activity. A refused
  one no longer keeps a forgotten server running or cancels a close. The app no longer contains
  three-cad-viewer's polyhaven.org address (its Studio lighting, which is off and the CSP refuses).
- MCP `show`: when the agent exits while an open page holds unsaved edits, the page is served until they
  are saved or discarded, or it is closed. If the command stops anyway, the page offers the unsaved edits
  as files for `specify-core write`. Closing a tab warns for edits held in the page too (it looked only
  at the session's answers).
- Local app: after a save, the page shows the file the session wrote (a copy, or the input in place): the tab title,
  heading, path and panel title take its name, and a reload opens it, not the input; `config.savedPath` says where it is
  (docs/open.md). If that copy was changed or removed since, the page says so and opens the input. A saved file's own
  "General notes" graphic is no longer drawn on the model beside the notes panel. The edits kept when a save lands are
  those not sent with it. Known limits: a same-row change made while a save is running can be refused again; a rare failed
  reopen can lose a revert; a renamed note attribute can still lose its graphic.
- Local app: the 3D view is beside the panel, as in the editor. In 0.3.0-rc.2 it ran under it, so the
  view's own controls (Show, turning, zoom, fit, home, see-through, the orientation cube and the part
  filter) could not be reached on a wide window.
- Stated BOM values now require a guarded `change` in edit lists. The feature table
  shows native data and explicit STEP property overrides as stated, with default
  proposals left as gaps.
- `fill` on a decided-none row was accepted; the 0.3.0 model treats it as a decision.
  To replace it, send `clear` and `fill` for its ID in one edit list. An equal fill is
  unchanged, including when both answers mean none.
- `fill` could also overwrite a stored choice such as `part.locating`. Repeating the
  choice is unchanged. To replace it, send `clear` and `fill` for its ID in one list.
- Diff and carry exclude features with a stored decision from `new_unstated`.
- Assembly carry preserves a decided-none material when copying the BOM.
- Multipart `serve` writes and Python's analysis-based planning reuse saved decisions
  when the caller omits those answers, including when taking defaults.
- Writer refusals explain when a prerequisite such as the general tolerance needs both
  `clear` and `fill` because it was decided none.
- `@draftwright/specify-ui`: confirming Material and then moving focus sends one answer, with the
  catalogue spelling for an exact case-insensitive match. Quick edits to different questions keep
  both answers when the first review is still pending.
- Changing or removing a requirement on a shared feature preserves its other requirements,
  including thread manufacturing data. Scoped saves replace the previous caller project.
- Carry verifies that numbered requirements are present in its output and reports omissions.
  Kept-thread comparisons include manufacturing data.
- MCP Save returns the saved feature table and analysis resources follow the session’s saved file.
- General tolerances can be changed on assembly parts. Typed tolerance blocks and ISO classes
  can be replayed, and free-text lines are kept in the general tolerance note.

- A reopened file's preview no longer plans the general dimensions the file already states
  (ADR P11), so the app's inspection list showed them twice, once as planned and once as the
  file's. The file's own rows in that list now read as planned ones: a location dimension is on
  the faces it locates, "from" its reference, and the file's surface texture keeps its number.
  A thread and a tolerance now read as planned there too (`M2×0.4-6H`, `⌖ ⌀0.3 Ⓜ`), from the
  engine's read-back fields; one stating more than its fields hold reads its whole text.
- The read-only view folds the dimensions a file states under its general tolerance into the
  "N dimensions under ISO 2768-m" row again (they are the file's own now, not planned).
- A stated ⌀3.3 H11, ⌖ ⌀0.3 Ⓜ and M2×0.4-6H no longer read back as `⌀3.3`, `⌖ 0.3` and
  `internal thread` (a 0.3.0 regression from reading stated PMI from the file, ADR P11).
- MCP `answer` stages an edit against the current STEP value when a row is already
  stated. Accepting the same value is a no-op. Save checks the stated value before committing.
- An approval the planner writes nothing for (a ⌀ left to the general tolerance on a datum's own
  faces) is no longer dropped silently: `not_written` says what was approved and that nothing
  of its kind was written, it is stored (`no_pmi`), and on reopening its row is decided on every
  route (the command line's `questions` and `write` and `serve` now take the file's stored
  decisions as answered, as the sessions do), so `questions --open` no longer lists it and a
  plain `write` of the saved file no longer refuses "incomplete".
- A location the planner shares across several holes is written unless the file already
  locates every one of them: on NIST CTC-05, 263.525 from face 9 to holes 37, 51/53 and 54/56
  was left out because hole 37 (datum B) is located, and the other holes lost their only x
  location.
- Stated text reads as a drawing does: no float noise (`⌀1.06500000000426` → `⌀1.065`), no
  trailing zeros (`0.016000` → `0.016`), and a dimension with no value in words (`Diameter,
  no value stated`, not `⌀` or `Location_LinearDistance`).
- A save that changes nothing keeps the file's bytes in an assembly whose parts are written in
  different modes (one with PMI added to, one without replaced); before, only all-Add or
  all-Replace saves did, and the stored-answer blocks were renumbered.

- Datum C is no longer asked once datum B is answered none, nor B (or C) once A is: a datum
  without the one before it makes no sense. A letter already given stays asked, so its answer can
  still be seen and removed.
- Later saves of an `open` (or MCP) session update the copy that session's last save wrote,
  instead of writing a new numbered copy each time. A file the session did not write, or its copy
  once changed or removed by anyone else, is never overwritten: the save takes the next free name.

## 0.2.1 (2026-11-20)

Read first:

- **No `--app` needed:** `specify-core open` and MCP `show` download the pinned Specify app
  (specify-ui v0.2.0) and the matching WASM engine on first use, verify their SHA-256, and cache
  them. `--app`/`SPECIFY_APP_DIR` and `--wasm`/`SPECIFY_WASM_DIR` still override.
- **Fixed: saves delete less.** Answers that write no PMI (no coating, a general hole, no
  flatness on a datum) are resumed on reopening instead of asked again, unless the file now says
  otherwise. A general note another tool added is no longer removed when an empty notes answer is
  stored (the known issue in 0.2.0's notes). Edited printed general tolerances, a second flatness,
  another tool's manufacturing process and another tool's hole position answered afresh are kept.
- **Fixed: a part with a face whose area cannot be computed** (a degenerate face some
  converters write) opens instead of being refused. That face is left out and reported as
  `unmeasured_face`, and the part has no planned dimensions (details under Fixed).
- **Rust API:** `features::Face.area` and `Face.centroid` are now `Option` (absent for an
  unmeasured face), and the WASM types mark them optional; Rust callers that read them need
  updating. The JSON only leaves them out for faces that used to refuse the whole part.
- **Conflict handling changes in 0.3.0.** In 0.2.x another tool's requirement is keep-only and
  `not_written` says to change it in that tool; the "use my answer" choice 0.2.0 announced does not
  come in 0.2.x. 0.3.0 treats the file's PMI the same whoever wrote it and lets a person or an AI
  change or remove any of it on purpose (ADR P11).
- **Known issue:** on a file an older Specify wrote (0.1.7), the editor's live preview can list
  location dimensions that saving then removes, and leave out ones that saving keeps. `write`'s
  "retired characteristic numbers" warning names what a save removed. 0.3.0 is planned to stop
  removing them (ADR P11).

### Added

- `open` and MCP `show` can download and cache a pinned Specify app and the release-matched
  WASM engine, with SHA-256 verification and a session API check. Local app and engine overrides
  remain available. `app.lock.json` pins specify-ui v0.2.0 (page contract `api` 1).
- The page's `config` gives `api`, the version of the page contract (docs/open.md): 1, the
  contract of 0.2.0. It changes only in a minor release, so an app can check it is built for
  the command serving it.
- The page's `GET file?rev=saved` serves the bytes the session's last save wrote (a copy
  beside the input, or the input after an in-place save, whether the page or an AI client saved),
  with the path in `X-Specify-Path`. It is 404 before a save, and 409 (or 404) if that file has
  changed (or gone) on disk since: other bytes are never served.

### Fixed

- A face whose area and centroid cannot be computed (a cylinder bounded by one closed circle,
  as some converters write a degenerate face) no longer refuses the whole part. Its entry in
  `faces` keeps its place (position = `id`) with no `area` or `centroid` and
  `unmeasured: true`; it is left out of every feature that uses it (and of a hole pattern with
  such a member, whatever quiddity reports for it), so of the questions, anchors, diff face
  changes and written PMI. The analysis reports it: an additive `unmeasured_faces` list of
  `{face, reason, detail}`, a `warning` problem with `code: "unmeasured_face"` in the review,
  and a warning in the CLI, serve and MCP. The rest of the part opens, is specified and written.
  Such a part has no planner frame (quiddity needs the solid's volume), so its rule-made
  intent is written without planned dimensions, and a `dimensions_not_planned` problem and a
  warning in the analysis and the write report say so; only that frame failure is tolerated.
  `Face.area` and `Face.centroid` are `Option` in the Rust API. A face whose surface did not
  resolve keeps its refusal, and the mesh lists the face as not triangulated.
  For pzfreo/quiddity#303.
- Reopening can resume a no-PMI face answer when each file item on its target faces has
  an exact match in the stored answers' plan or the available plan with remaining
  defaults accepted. Datum questions check both versions of the same datum. Part settings
  compare every file entry, including each note, regardless of authorship. Withheld
  answers follow ordinary file-PMI handling and stay in the file for reevaluation.
  That release’s batch approval stored the defaults it took that wrote no PMI.
- Saves preserve edited printed general-tolerance notes and marked tolerances hidden by
  imported tolerances. If comparison fails, reopening withholds the saved answers while
  protecting the file's readable PMI (with an analysis warning from the CLI, serve, MCP and
  Python; not yet from WASM or the page's session).
- Reopening a STEP file detects manufacturing-process edits and removals against saved
  answers even after the STEP provenance markers have been stripped. CLI and editor
  rewrites preserve unmarked foreign process attributes, including text outside Specify's
  options. A Keep of Specify's process permits later replacement of the UDA with the
  recorded property-set name and items.
- A fresh answer no longer replaces another tool's requirement. After a save kept another
  tool's hole position over a contradicted stored answer, reopening read it as the file's
  answer together with Specify's own location dimensions, and answering the question again
  replaced it (CLI, editor `writePmi` and MCP; also in 0.2.0). Such a question is now
  `resume.foreign`, not asked, and its answer is neither written nor stored. A Keep of a
  foreign conflict is no longer stored as permission to replace it. `not_written` names the
  cause: "another tool's requirement holds this question; keep it, or change it in that tool".
  Known limit: a file saved by 0.2.0 after such a Keep still records it, and an answer can
  still replace that requirement.

### WASM API

- `AnalysisFace.area` and `AnalysisFace.centroid` are optional, and `AnalysisFace.unmeasured?: boolean` is added: a face whose area and centroid cannot be computed keeps its place in `analysis.faces` with `unmeasured: true` and no area or centroid. Other faces are unchanged. For pzfreo/quiddity#303.
- `IntentEngine.review` can withhold no-PMI answers where the file states PMI with no
  exact match in either comparison plan.
  `IntentEngine.writePmi` retains those file requirements on save.

### Known limits

- When another tool strips all of Specify's markers from a replace-written STEP file and
  leaves no process evidence, rewrites restore saved answers and drop edited items, as in 0.2.0.

## 0.2.0 (2026-11-19)

Read first:

- **Fixed: rewriting a file Specify wrote no longer drops PMI** (ADR P9; details under Fixed).
  Before, a rewrite from the editor, `write` or a session dropped PMI another tool had added,
  and defaults written but never stored as answers. Two cases are still dropped, as before: a
  default whose faces another tool moved, and Specify-marked PMI written from a raw intent where
  no default exists.
- **Preview:** the Specify page (`specify-core open`, `open --diff`) and MCP `show` need the
  built app until it is bundled: `--app DIR` or `SPECIFY_APP_DIR` (and `--wasm DIR` or
  `SPECIFY_WASM_DIR` when the engine is not in the app's `wasm/`). For MCP `show`, only the
  environment variables.
- **Conflicts with another tool's PMI:** when a requirement another tool wrote contradicts a
  stored answer, Specify offers only to keep the file's requirement; it never replaces it. A
  "use my answer" choice comes in the next release.
- **Asked again on reopening:** defaults taken that write no PMI (no coating, a general hole,
  no flatness on a datum) leave nothing in the file to read back, so a reopened file asks them
  again. Answers given and stored are resumed.
- **Exports take only approved defaults** (`questions --resolve-defaults`, serve, Python, WASM
  `exportAnswers`): pass the approvals to keep an export complete. The editor's Answers (JSON)
  export is unchanged until the editor sends approvals.
- **Upgrading from 0.1.18** (details below): `specify-core open` no longer takes `--site` or
  `--editor` and no longer hands the file to draftwright.io; MCP `write_pmi` refuses a boolean
  `accept_defaults` (pass the approved defaults with their values); Rust `api::export_answers`
  takes approvals and returns `Exported {answers, missing}`; `analyse`'s `resume` gains
  conflicts and `present`, and a reopened file's `existing` and `part` are no longer empty; the
  page's Save sends `{rev, acceptDefaults}`, not the STEP's bytes.

### Added

- docs/rule-sources.md: where each of Specify's defaults and tables comes from (standard,
  edition where recorded, convention, vendor figure or assumption) and where it is in the code,
  with the review still open (for #196).
- Every default carries a structured `source` beside its `basis`: `{rule, kind, refs}`, the
  rule's stable id, `standard`/`convention`/`vendor`/`assumption`, and the standards it cites
  (edition and clause where recorded). In `api::review` and WASM `review`, the MCP `questions`
  tool, Python `Question.source`, and CLI `questions --sources` / serve `questions` with
  `"sources": true` (without them the Python-compatible document is unchanged); `review` and MCP
  `characteristics` give `sources` beside the preview intent, and answer exports `_specify.sources`.
  Additive: `Question::to_dict`, intents written and the STEP are unchanged. Rule ids are
  listed in docs/rule-sources.md (for #196).
- Agent-first Specify sessions (docs/session.md): `specify-core mcp` holds each opened file's
  answers as a session with a `rev` and its last 256 changes, and its new `show` tool serves the
  Specify page (docs/open.md) for that session on 127.0.0.1 and opens the browser, so the agent
  and the person edit one set of answers. New MCP tools `changes` (what changed since a `rev`),
  `show` and `save` (the specified STEP written beside the file, or over it when opened
  `in_place`; `accept_defaults` required, the defaults the person approved with the values they saw). `open` takes `old`, `old_answers` and `in_place`,
  and with `old` compares the revisions as `diff` does and starts from the carried answers;
  every tool that reads the answers returns `rev`. `answer` takes `partial: true` (every valid
  answer applied in one rev, each id's outcome or refusal given) and `questions` `compact: true`
  (the open questions as `{id, prompt, choices or hint, suggested?, rule?}`); the server's
  instructions give the two agent patterns (intent known: answer in one call, ask the gaps;
  no context: `show`) and ADR P9 (never a default as intent). Set up with
  `claude mcp add specify -- specify-core mcp`.
- `specify-core open --diff OLD NEW [--answers FILE]`: the page shows what changed (`GET diff`,
  what WASM `diff()` returns, `{report, markdown, view}` or for an assembly
  `{report, markdown, parts}`, built by the same code, now `revision::part_diff` and
  `revision::assembly_diff`; `GET file?rev=old`) and starts from the answers `specify-core diff`
  carries to NEW; Save writes NEW.
- The page server holds the session: `GET`/`PUT answers` (a stale `rev` is refused with the
  current answers) and `GET events` (server-sent events: the state, then every change and save,
  at most 4 streams); `config` gains `mode`, `path`, `part`, `oldName` and `oldPath`.

### Changed

- Answer exports no longer take every default (ADR P9: a default becomes intent only when the
  person approves it). `api::export_answers`, CLI `questions --resolve-defaults`, serve
  `export_answers`, WASM `exportAnswers` and Python `api.export_answers` export the answers given
  plus exactly the defaults approved by part, `{"<part>": {"<id>": value}}` with the value the
  person saw (the former CLI approval-file option, serve and Python `accept_defaults`, WASM's second
  argument); without approvals, no defaults. An approval that is not an open question's
  default, or whose default has changed, is refused naming the part and question (serve adds
  `expected` and `current`). Another part's approvals do not apply. Open questions and carry
  blocks no longer refuse an export: it is written incomplete, blocks kept in
  `_specify.unresolved`; serve's result adds `complete` and `missing`, and the CLI lists the
  open questions on stderr. `api::export_answers` now returns `Exported {answers, missing}`;
  `api::with_approved` is the one approval check, shared with the page's Save and MCP.
  `exportAnswers` now needs approvals for defaults; the editor's Answers (JSON) export, which
  uses `acceptDefaults`, still includes every default until the editor moves to
  `exportAnswers` with approvals.
- On reopening a file Specify wrote, the PMI is the truth (ADR P9 §3): `analyse` reads the
  file's PMI and part settings first and compares them item by item with what the stored
  answers would write (the revision diff's PMI item matching, every face its own). Answers
  the file agrees with resume (`resume.answers`) and their items are not repeated; defaults
  the file states as written but never stored as answers are `resume.present` (answered by
  the file, still answerable); Specify's PMI no stored answer states, stated otherwise than
  its default, answers its question (`resume.file`, kept on writing, not a conflict); the
  file's other PMI is `existing` and `part` (before, a resumed file gave `existing: []` and
  `part: {}`). A stored answer the file
  changed or removed is a conflict, `resume.conflicts: [{id, stored, file}]` with an analysis
  warning each: the file's items stay in `existing` tagged `question`, the answer is not
  resumed and its question is not asked until decided, by answering it (restore; the file's
  items give way on writing) or listing it in `_specify.keep` (keep the file's). `review`,
  WASM `review` and MCP `open`/`questions` present undecided conflicts as `conflicts`
  (`kind: "conflict"`, choices keep/restore); MCP `answer` takes `keep: [id]`, and the tool
  descriptions tell an agent to put conflicts to the person, never decide them. Rewriting a
  reopened part keeps PMI another tool added and undecided conflicts' items: a
  replace-written part with unmarked PMI is rewritten as a scoped Add, replacing only
  Specify's marked requirements (before, a rewrite dropped the added PMI, and the editor's
  preview write dropped defaults written but not stored). Files from before #22, with no
  marked requirements, open and rewrite as before. See docs/answers.md.
- `specify-core open STEP` serves the Specify app itself on 127.0.0.1 instead of handing the
  file to draftwright.io: the app, the engine, the file and its settings are served under a
  random one-off path, and Specify's Save writes the specified STEP next to the input
  (`<name>.specified.step`, then `-2`, `-3`, …; never overwriting), or over it with
  `--in-place` (the original kept once per run as `.bak`; a link's target is replaced and the
  link kept). Saves go beside the path as given, even when it is a link. `--read-only` refuses
  saves, `--port N` picks the port. Nothing depends on draftwright.io and Chrome no longer asks
  about local-network access. An open page sends a heartbeat (`GET config`) every 30 s; the
  command stops 90 s after the last page is closed, or after 30 minutes without a request.
  Until the app is bundled, `--app DIR` (or `SPECIFY_APP_DIR`) names the built app and
  `--wasm DIR` (or `SPECIFY_WASM_DIR`) the engine's wasm-pack `pkg/`. The contract for the
  app's authors is docs/open.md.
- Save from the page sends `{rev, acceptDefaults}` (JSON; `acceptDefaults` required, by part
  `{"<part>": {"<id>": <value>}}`, exactly the defaults the person approved with the values
  they saw, checked against the current defaults and applied together on that part only, ADR P9), not the STEP bytes. A save writes only parts with answers, and a part
  joining the session is a change (`joined`): the command writes the session's answers with `specify-core write`'s writer, so a
  save from the page and one from the agent write the same file. An incomplete save is written
  (what is answered, the answers stored so reopening resumes them) and answers `complete` and
  `missing`; an in-place save always writes from the file as opened, and refuses (409) a file
  changed on disk by another program. `--read-only` also refuses answer changes.
- MCP `write_pmi` and `export_answers` no longer take every default (ADR P9): they write or
  export what is answered plus exactly the `accept_defaults` given (`{"<id>": <value>}`, the
  values the person saw, checked against the current defaults), incomplete allowed, with
  `complete` and `missing`; `write_pmi`'s boolean `accept_defaults` is refused.
- `specify-core diff`, MCP's `diff` and the sessions compare through one function
  (`revision::compare`).

### Removed

- `specify-core open`'s `--site` and `--editor`, and its handoff to
  draftwright.io/specify?open=….

### Fixed

- Reopening and writing again a file Specify wrote no longer drops PMI (ADR P9): requirements
  another tool added (unmarked), defaults written but never stored as answers, a stored answer
  the file contradicts (until the person decides), and a conflict kept are all kept, through
  the CLI's `write`, WASM `writePmi`, a session save and MCP; another tool's requirement in
  conflict stands against any answer, saved answers included. Known limits, both also lost
  before this change: a default whose faces another tool moved, and Specify-marked PMI
  written from a raw intent where no default exists, are still dropped on rewrite.
- `diff` on a symmetric part, where the old part fits the new one turned (180° say) as well as
  it lies, broke the tie by the file's frame without saying so. It still matches in the file's
  frame, now a stated rule in docs/diff.md, and says so: report.md's "Matched in the file's
  frame; a 180° turn about Z fits equally." and report.json's `frame_tie`. The verdict and
  carried answers are unchanged.
- `diff`'s PMI change list paired a removed hole's requirement with the one on the hole that
  took its face numbers ("80 → 30") through their shared face-numbered id. A same-id pair now
  must agree with the face correspondence, so the removed hole's requirements are removed and
  the surviving holes' unchanged. A removal is `retired` only from a carried number history:
  with fresh numbers it is `removed`, so a number is no longer listed as retired and given to
  another item. Carried answers and written PMI are unchanged.
- `diff` reported a body or a hole pattern as moved when a hole was cut into it or its holes
  were resized ("thin wall body: moved X −0.1", "1 hole pattern moved"): its centroid moved,
  its faces did not. A feature now moves only when its faces do. A pocket or slot moved on a
  part too sparse to align (only face lines before) is now reported moved.
- `diff` named a thin wall body a "thin wall bodie"; families ending in `-ies` now read `-y`.
- `diff`'s requirements to check repeated a feature's change for each of its requirements and
  named a position tolerance by its planned locations ("70; 50; 50; 35; ⌖ ⌀0.2Ⓜ A B C"). One
  line now names the change once, with each requirement as the PMI list names it.
- `diff` counted a requirement that was only numbered differently as a change to the PMI. It is
  counted apart in the summary ("N characteristic numbers changed (requirements unchanged)"),
  and Markdown lists it after the changes as unchanged.
- The release's npm job failed for 0.1.18: `npm pack` read the relative `release/pkg` as a
  GitHub repository. `tools/npm_package.py` passes an absolute path; a test packs a relative
  directory with npm.

### WASM API

- `engine.exportAnswers(answersJson, approvalsJson?)`: exports the answers given plus exactly the
  defaults in `approvalsJson` (`{"<part>": {"<id>": value}}`; none when absent), never every
  default (ADR P9). Open questions and carry blocks no longer throw; an approval whose default
  has changed does.
- WASM `writePmi`'s report says whether the answers were complete: `complete` and `missing` (the
  required questions still open). An incomplete set is still written, as before.
- `diff()`'s PMI items gain an optional `detail`: the explanation that used to be appended to a
  retired item's `reason`, which is now always the plain code.
- `engine.review` / `review` add `conflicts` (only when there are some): a reopened file's
  stored answers its PMI contradicts, `{id, kind: "conflict", text, stored, file, choices}`;
  `snapshot().analysis.resume` adds `conflicts` and `present`, and `existing`/`part`
  now hold the file's PMI its answers do not explain (ADR P9). Answers accept `_specify.keep: [id]`. The
  generated declarations are unchanged.

## 0.1.18 (2026-11-17)

### Added

- `specify-core mcp`: a Model Context Protocol server, so an LLM client (Claude Code, Claude
  Desktop) can specify a part. It speaks revision 2026-07-28 (`server/discover`, per-request
  `_meta`) and the legacy 2025-11-25 (`initialize`), over stdio or, with `--http`, Streamable
  HTTP on 127.0.0.1 with a random bearer token and `Host` and `Origin` checks. Its tools are
  `list_parts`, `open`, `questions`, `answer` (free text interpreted), `review`,
  `characteristics`, `read_pmi`, `write_pmi`, `export_answers` and `diff`, each with an output
  schema. Each open document's analysis and mesh are resources. Documents and answers are held
  in memory by a document handle; an `answers_file` keeps the answers on disk. Paths are
  limited to `--allow` directories, and nothing is overwritten without `overwrite: true`. See
  docs/mcp.md.
- The WASM package is published to npm as `@draftwright/specify-core-wasm`, from 0.1.17: the
  release archive's files, with `package.json` scoped (`tools/npm_package.py`). A published
  release publishes it through npm trusted publishing (`release.yml`, environment `npm`); a
  manual run publishes an existing release. The `specify-core-wasm-<version>.tgz` release
  assets are unchanged.

### Fixed

- The WASM package's README (shown on npm) said AGPL-3.0; the package, haecceity and quiddity
  are Apache-2.0. Its documentation links are absolute, so they work on npm.
- The WASM release archive and npm package carry NOTICE beside LICENSE (Apache-2.0 4(d)), from
  0.1.18. CI and the npm job refuse a packed tarball without both. The `.wasm` and `.js` are
  unchanged.
- The npm job passes no `NPM_TOKEN`: it publishes through npm trusted publishing (OIDC) only.

## 0.1.17 (2026-11-16)

### Added

- specify-core is published to crates.io (`cargo add specify-core`, `cargo install
  specify-core`). A published GitHub release publishes it through crates.io trusted publishing
  (crates.yml), as python.yml publishes the wheel. The crate holds the library and the command
  line; the kernel pins name the crates.io version beside the git tag. The WASM crate stays
  unpublished there.
- An analysed hole's `cbore`, `spotface`, `outer_steps` items and `csink` list their own sorted
  `faces`, a part of the hole's `faces`, so a B-rep editor can tell the counterbore or seat
  from the bore (#180). Omitted when quiddity does not know them.

### Changed

- quiddity and haecceity 0.5.4 (release tag `v0.5.4`, also on crates.io). Hole faces and
  every other recognition output are unchanged apart from the sub-record `faces` above.

## 0.1.16 (2026-11-15)

### Added

- The Python wheel supports CPython 3.11 and later (abi3-py311; was 3.12). Nothing in the
  package needs 3.12; the wheel smoke suite now also runs on 3.11 (#183).
- A loaded part recognises its features once: a `LoadedPart` keeps quiddity's recognition, so
  `analyse(old)` followed by several `diff(old, new_i)` recognises `old` once (#180).
- Python `load` takes the STEP file's `bytes` (with an optional `name`) as well as a path, and
  `part=` selects a part of an assembly from bytes (#180).
- The diff report lists `other_faces`, the changed, removed, new or ambiguous faces that no
  feature explains (a plane's offset along its normal, a cylinder's radius and axis move, area),
  with `unchanged_faces` and `context_faces`, and a Markdown section "Other faces" (#180).
- Python `diff(..., image_width=N)` also returns the change picture as PNG bytes under
  `"image"`, from the same comparison (#180).
- `mesh` accepts CLI `--max-deviation-mm` and `max_deviation_mm` in serve, Python
  and WASM snapshots, from 0.001 mm (#162). It measures the emitted triangles and boundary
  chords against the exact surfaces and trim curves, refines until the bound is met, and
  reports both the requested and the achieved deviation; a face that cannot be verified
  refuses the whole mesh, naming that face and why. The achieved value is exact (to the
  0.0001 mm output rounding) on planes, spheres, and line and circle trims, and a sampled
  maximum on other surfaces and trims. Omitting the option keeps mesh v2 bytes unchanged.
  Faces are meshed independently, so the result is not guaranteed watertight. See
  [mesh tolerance](docs/mesh-tolerance.md).
- Analyses whose shared dimension planner cannot build an input now include
  `dimensioning: {applicable: false, reason}` rather than omitting it (#162).
- `analyse` and `mesh` take `-o -`: the JSON goes to stdout and the one-line summary to stderr,
  so the output can be piped into another program. With a file, nothing changes.

### Changed

- quiddity and haecceity 0.5.3 (release tag `v0.5.3`). A top-filleted or domed boss's height
  includes its end round however short the boss is, so shortening one reports its real
  change (13 → 8, not 13 → 5; #181). Sloping-entry hole depths are planned from the
  axis/entry-plane intersection, which the writer already wrote; it now writes the planned
  nominal as is, and a plan that disagrees with the geometry is not written rather than
  corrected.
- quiddity and haecceity 0.5.2 (release tag `v0.5.2`; recognition is that of 0.5.1, which
  lays GD&T frames out CAD-like in written presentations).
- quiddity and haecceity 0.5.0 (release tag `v0.5.0`). Fingerprints are now version 4,
  and quiddity refuses to correspond version 3. Saved answers still attach by face name
  or by the unchanged faces; where neither holds and only version 3 geometry is saved
  (answers kept outside the STEP for a changed part), unnamed faces are left for review.
- `same_as` now counts a stated manufacturing process, using the saved answer before the
  file’s value, so congruent parts group as draftwright’s pack does. Guessed and defaulted
  processes do not count; bought parts have no process.
- The reviewed WASM size ceiling is raised from 15,000,000 to **16,500,000** bytes (maintainer, 2026-11-09), after the deviation-checked mesher (#162) measured 15,002,152 bytes.

### Fixed

- BOM item numbers survive the fingerprint version change: a BOM history written before
  quiddity 0.5.0 is re-fingerprinted from its own file, by each entry's item number or
  unique part name, so its parts keep their numbers and answers instead of being renumbered.
- Planner dimensions on floor-bearing holes leave the planar floor out of their
  depth and location dimension carriers; the bore (and any cone) carries them.
- Revision reports fold a pocket and its section recess into one change when their
  supports differ only by the pocket’s adjacent planar floor.
- Answers without face evidence can follow a unique same-family feature whose ID
  adds faces to the saved ID. Ambiguous matches stay unresolved for review.
- Reopening a STEP with verified schema-1/2 saved answers keeps current thread and
  position editor IDs when a kernel upgrade adds a hole floor to its feature ID,
  avoiding false removals and duplicate position changes in revision reports.

### WASM API

- `IntentEngine.snapshot(max_deviation_mm?)` accepts an optional mesh deviation in mm,
  at least 0.001, and throws if the requested mesh cannot be verified (#162).
- docs/wasm.md links to pzfreo/draftwright, renamed from draftwright-rust; the API is unchanged.
- `IntentEngine.parts` `same_as` also requires the same stated process (docs/wasm.md); the API
  is unchanged. The reviewed snapshot drops a doc comment (#162) that the API check strips.

## 0.1.15 (2026-11-07)

### Added

- `parts` (CLI, serve, Python, WASM `IntentEngine.parts`) gives each copy `faces_of_first`: for
  each of its faces, in its own order, the face of its first part (`same_as`) it lands on, the
  pairing quiddity's congruence check proves; `null` where `same_as` is (#150). A turned copy,
  or one whose file lists its faces in another order, numbers its faces differently from the
  first, so an answer given for faces (a datum, a feature question) carries over only through
  it.

### Changed

- `same_as` compares only the saved `part.*` and `bom.*` answers. Answers given for faces
  (datums, feature questions, `extra.*` requirements) may be shared through `faces_of_first` or
  given per copy, so a copy whose datum or hole answers were given separately stays a copy of its
  first part (#150).

## 0.1.14 (2026-11-07)

### Added

- `parts` (CLI, serve, Python, WASM `IntentEngine.parts`) gives each part `same_as`: the index
  of the first part it is a copy of, or `null` (#150). A copy has the same geometry moved by a
  proper rigid motion, proven face by face (quiddity's `congruent`, the check draftwright's pack
  uses), and states the same BOM facts (part number other than a bare `PRODUCT.id`,
  description, revision, make/buy, material, optional, stock) and the same saved answers.
  Names and defaults never decide it. Every part keeps its own index (decision D1), so saved
  answers are unaffected; a picker can show `M3×8 hex bolt ×4` from the first and its copies.
  Only parts sharing a face count with another are built, so a file of distinct parts costs
  the same as before.

### Changed

- Move native, WASM and Python builds from quiddity/haecceity v0.4.8 to v0.4.9 (`17a883aa`),
  taking quiddity with `default-features = false, features = ["presentation"]` so its new
  `cli` feature (clap) stays out of every build. Recognition `/6`, fingerprints `/3`, the PMI
  reader string `/19` and both packaged schemas are unchanged. One corpus expectation changes:
  `mfcadpp_holdout/363` gets quiddity #215's circular blind step on faces 20 and 24 in place of
  `cylindrical_profiles:20`.

### WASM API

- A refusal to write a BOM into a file with no assembly structure (`writePmi` with `bom=true`,
  or a stale `bom.*` answer) now carries the stable code `bom_no_assembly:` (`bom::NO_ASSEMBLY`)
  before its message, so the editor can match the code instead of the prose. 0.1.13 changed
  the `bom=true` message, which broke the editor's text match (its fallback for loose parts).

## 0.1.13 (2026-11-07)

### Changed

- Move native, WASM and Python builds from quiddity/haecceity v0.4.7 to v0.4.8
  (`449ab51d`). Writes that carry general notes add a default AP242 Notes saved view
  facing their annotation plane (quiddity #198); Add keeps foreign views and reuses its
  own, edition-1 Add skips it, and Remove/Replace clean it up. New draughting models get
  unique names, materials without a separate name repeat their id as description, and
  presentation follows the CAx-IF PMI Recommended Practice 4.1 (#193). Recognition `/6`,
  fingerprints `/3` and both packaged schemas are unchanged.
- Adopt reader `haecceity-pmi-read/19` in place of /17.
- Add optional `saved_view_findings` (`{kind, part, ids, entity, detail}` kernel findings
  about the Notes saved view) to native/CLI, Python and WASM write reports.
- Written STEP bytes change for these 0.4.8 causes only: the Notes view, the material
  description, RP 4.1's FILE_DESCRIPTION reference and curve-set names, and `PMI callouts (2)`
  model names. As a result, all fourteen cross-engine byte goldens are regenerated and
  recaptured, and the BOM opt-in, legacy settings-only and unnamed-revision hashes are
  updated. An Add over Specify's own output now rewrites the kernel's own Notes view in place
  and retires its private camera; every other original entity keeps its bytes.
- Known differences: the frozen Python reader no longer reads a material written without a
  separate name (`material identification (no separate name)`) on single-part files; Rust
  still reads it.
- The carried `specify-core original` record also stores the original `FILE_DESCRIPTION`
  (`description`), because v0.4.8 writes add the PMI RP 4.1 reference to it (#193).
  `original()` (native and WASM) restores it, so it again gives back the source exactly.
  Without this, every new write returned `undefined`. A record without `description`, from an
  earlier write, gains one when that file is rewritten. Readers that restore only
  `FILE_SCHEMA` (the editor's `originalOf` fallback) now differ from the source in that
  statement.
- The BOM questions are `routine`, not `required` (`reviewed()` no longer overrides them), with
  short prompts (`Made or bought?`, `Description`, `Part number`, `Revision`, `Optional item?`),
  `why` "Shown in the drawing's parts list." and the make/buy proposal as the `reason`
  ("From the file", "Your answer", or "Proposed: made/bought (…)"). The one `check` is a
  standard-hardware name on a part recognised with pockets or keyways (proposed made; its reason asks which). Part number and revision
  carry no suggestion. `bom.stock` is no longer asked: it follows make/buy, is still proposed
  by that release's BOM opt-in and an explicit answer is still written. Suggestions stay
  out of `default`. The old PMI default-approval option wrote no BOM field.

### Fixed

- The `bom.*` questions are asked only of a file the BOM can be written into: an assembly
  product definition with a shape and an assembly occurrence of every part, the writer's own
  condition (#149). A file of several products with no `NEXT_ASSEMBLY_USAGE_OCCURRENCE` is no
  longer asked them, and writes without `--bom`; `--bom` on it is refused as on a single part
  (now saying the file has no assembly structure, so there is no BOM to write),
  and a stale `bom.*` answer is refused by the writer as before. `bom` still lists its rows.

### WASM API

- `WriteReport` adds optional `saved_view_findings: SavedViewFinding[]`, absent when empty;
  new `SavedViewFinding` (`kind`, optional `part`, `ids`, `entity`, `detail`).

## 0.1.12 (2026-11-06)

### Added

- How a part is made: `part.process` (`machined`, `3D printed: FDM`, `resin`, `powder`,
  `metal`, `sheet metal`, `moulded`, `cast`), asked last of every made part, after all
  existing questions, and never blocking a write. With no answer and no file value a part is
  machined and every question, default and write is unchanged; the machined default is never
  added by accepted defaults. A printing-class material suggests its printed process
  (attention `check`). The process sets defaults only: printed parts default to a ± general
  tolerance from vendor figures (written as a part note, as the kernel's general tolerance is an
  ISO 2768 class), clearance holes without an H11 fit, with `heat-set insert` and
  `printed thread` offered (written as hole notes) and ± locations, and are not asked roughness, edges or coating;
  sheet metal, moulded and cast parts are not asked roughness. An answer such a process leaves
  unasked, or only another process offers, is an `unasked` row (#126). Stored as the CAx-IF UDA set `specify process`
  (`manufacturing_process`) on each product definition, with the BOM's
  `default.manufacturing_process` marker for an accepted suggestion; read back as answered,
  file (another tool's) or default, and a stated value is not asked. Bought parts are asked
  no process. Shared by native/CLI, serve, Python and WASM questions, apply and write; an older
  Specify refuses an answer file holding `part.process`. See `docs/process.md`.
- `specify-core completions SHELL` prints a shell completion script (bash, zsh, fish,
  powershell or elvish) to stdout; the README gives the install one-liners.

### Changed

- The command line is parsed by clap instead of a hand-written argparse-style parser. Commands,
  arguments and defaults are unchanged, and so are exit codes for everything that worked before
  (usage errors still exit 2), but help and
  usage errors are clap's text rather than argparse's, and `-h` and `--help` both give a
  command's full help. The top-level help now lists `diff`, `open` and `bom`, which were left
  out to match Python's text, and a prefix of `--help` at the top level (`--he`, `--h`) prints
  the help (exit 0). The writer at that release accepted positional arguments after an option and wrote both
  pairs and `write S A -o OUT B` the pair `A B`, where argparse left `C D` and `B`
  unrecognised. The WASM build leaves the command line out (the root crate's default `cli`
  feature, off for `specify-core-wasm`).
- `specify-core open`'s help and the README name the prompt Chrome shows the
  first time ("draftwright.io wants to access other apps and services on this device"): Allow
  lets the page fetch the file; if it did not open while the prompt was up, stop the command
  and run it again; a Block is undone in draftwright.io's site settings.

## 0.1.11 (2026-11-05)

### Fixed

- The BOM `stock` proposal follows make/buy: bought parts (such as the gramil grub screw,
  washers and pan-head screws) are proposed `from stock`, made parts `to be made`, and
  `not known` proposes nothing. Before, every part was proposed `to be made`, so accepted
  BOM suggestions marked bought hardware as made in-house. Applies to `bom` rows, the
  `bom.stock` suggestion and `accept_suggestions` (where an explicit `bom.make_buy` answer
  decides it); explicit and file stock values are unchanged. A stock suggestion accepted
  into a file before this fix is re-proposed from make/buy when the BOM is read.

## 0.1.10 (2026-11-04)

### Added

- Review `problems` state each sealed interior void (an `interior_voids` feature whose
  kernel record is a `closed_shell` measurement) as an `info` fact with
  `code: "interior_void"`, its `feature`, `faces`, the kernel's `estimated_volume` and,
  for a capped cylinder, `diameter` and `length`: "Closed internal cavity ⌀2.5 × 12
  long: no opening to the outside; can't be drilled, tapped or moulded as modelled."
  Grid-sampled chambers behind openings are not stated. Shared by native review, serve,
  Python `problems` and WASM `review`; no question is added or removed.
- `specify-core open STEP` opens a STEP file in draftwright.io/specify (`--editor`: /editor)
  with nothing to click and nothing uploaded: the file is served once on 127.0.0.1 at a
  random one-off address, to the editor's origin only (with Chrome's Private Network Access
  preflight), and the command exits once it is fetched or after 10 minutes. `--site ORIGIN`
  points it at another deployment; `--no-browser` prints the address instead of opening it.

### Changed

- Move native, WASM and Python builds from quiddity/haecceity v0.4.6 to v0.4.7
  (`dcba9d38`). Sealed interior voids are reported only as `interior_voids` (each
  sealed shell gets an exact `closed_shell` record), no longer also as holes.
  Dimensions with no stated value are written through unchanged; a projected zone
  with no end geometry is read as a `fact` finding. An Add needing the new R3
  integer-literal repair is refused with its ids, as R1/R2 are. Recognition `/6`, fingerprints
  `/3` and both packaged schemas are unchanged.
- Adopt reader `haecceity-pmi-read/17` in place of /15.
- Add optional `retained_shared` (ids of auxiliary support Replace kept for PMI it
  cannot read) to native/CLI, Python and WASM write reports.
- Known differences: NIST CTC-04's projected zone #18897 is a `fact` finding (formerly
  nonconformance); cgb217's void shell (faces 361-363, from `BREP_WITH_VOIDS`) is a
  Rust-only interior void, and its two former cylindrical-profile entries are kept as
  `resolved`. Cross-engine byte goldens, readbacks and no-BOM hashes are unchanged.

### WASM API

- `WriteReport` adds optional `retained_shared: number[]`, absent when empty.

## 0.1.9 (2026-11-04)

### Added

- Export the complete answer set before writing with `questions --resolve-defaults
  --step STEP`, serve `export_answers`, Python `api.export_answers` and WASM
  `engine.exportAnswers`. Accepted defaults are explicit, including dependent questions;
  sidecars carry verified `_specify.evidence`, sort keys recursively and refuse incomplete
  sets or unresolved carries. Existing partial-default operations keep their shape.
  WASM export and write check evidence before feature IDs, so a full old map with
  disappeared features reports stale geometry rather than an unknown feature.
- Add Amy's cadgen PMI plate (gist, MIT) as a fixture with cadgen's own AP242 semantic
  PMI. Tests check that it reads once as foreign PMI: ISO 2768-mK general tolerance, basic
  30/50, and no extra Specify size or location requirement beside its dimensions.

### Changed

- Move native, WASM and Python builds from quiddity/haecceity v0.4.4 to v0.4.6
  (`1ebf8cb6`).
  Add preserves original entity bytes in the kernel; a datum on a kept carrier
  gets a separate `.T.` datum feature. Add upgrades requiring source repairs
  refuse with entity ids and repair details, without a Replace retry. PMI-less
  inputs continue selecting Replace before writing.
- Share per-face geometry carriers and reference datum features directly (quiddity#181).
  Specify stamps new complex carriers and protects carriers and face support shared
  with foreign requirements during owned-item removal; characteristic numbers stay stable.
- Adopt reader `haecceity-pmi-read/15` in place of /14, including authored standalone
  members named `haecceity.feature/1`. A datum whose feature reaches no face is an
  `Unresolved` finding, surfaced as a new `PMI unresolved datum …` analysis/CLI warning.
- Refresh cross-engine STEP byte goldens and four no-BOM hashes for shared-carrier
  and direct-datum links and quiddity#184's notes placement clear of drawn ink. Per-case
  reasons are documented in the fixture README. All fourteen independent Python
  semantic readbacks remain identical; both part-index refusals stay fixed.
- Add optional `geometry_carrier_exemptions` (`{part, condition, aspect, feature}`),
  `preserved_normalizations` (`{id, normalization}`) and `presentation_warnings` to
  native/CLI, Python and WASM write reports. Update the packaged presentation schema
  for optional model-space `Graphic.leader`; the semantic schema stays unchanged.
- Source the v0.4.6 kernel from `pzfreo/quiddity`, renamed from `pzfreo/quiddity-rust`.
  The crates remain named `quiddity` and `haecceity`; GitHub redirects the former URL.

### Fixed

- An answer valid in form whose question is not asked given the other answers (e.g.
  `datum.A.flatness` or `hole.position:*` with `part.locating` `"± dimensions"`) is listed in
  every write report's `not_written` with the reason, instead of being dropped silently. It
  stays stored and exported; `apply` does not refuse it. Rust `api`, CLI, serve and Python now
  refuse an answer ID no question can have (`unknown answer ID`), as WASM already did.
  A carry block applies only while its question is asked; otherwise it is listed the same
  way, and it refuses again once later answers ask the question. A STEP keeps such a block
  in its stored-answers payload (`unresolved`, beside `answers`) and restores it on reopening;
  older builds ignore it. Unknown IDs stored by earlier versions are left out on reopening
  with a warning, not refused. `preview` no longer computes these rows; the editor's write
  adds them. For #126.
- Preserve dropped revision-stable datum/part/BOM answers as `_specify.unresolved`
  carry blocks: CLI, serve, Python and WASM bulk defaults cannot silently replace them.
  Failed feature carries remain report-only: old face-based IDs may name a different
  feature in the destination. Explicit answers clear stable question blocks, which
  `questions` and review now show as required, with no default and the diff reason.
  Diff answer maps also carry the in-STEP face evidence; write refuses
  stale evidence before output, naming CLI answer files and directing callers to diff.
  Plain maps remain compatible and cannot detect changed in-range face identities.
  **Re-run `diff` to regenerate changes files from released v0.1.8 and earlier**: their
  metadata-free `changes/answers.json` cannot reveal dropped answers, so the literal
  the archived CLI’s old-file default-approval repro exited 0 on the updated tools.
  Older Specify/editor WASM builds reject new `_specify` maps as `unknown answer ID`;
  older CLI and Python installs may accept and ignore `_specify`, without its evidence and
  carry-block checks. Old plain files remain compatible with new tools.
- For #123, #124, #125: diff maps an added requirement's (`extra.*`) `faces` and
  `reference` through the same face matching as datums, on unnamed parts as on named
  ones, instead of keeping old indices that could name another feature under an `ok`
  verdict. A face with no match leaves it `orphaned`, several `ambiguous`. A carried
  answer the new part refuses (a size whose two holes now differ) is listed as
  `unresolved` with the refusal instead of raising, so the rest of the report is
  returned. A refusal naming no answer is pinned only on one whose removal clears it;
  otherwise the answers stay carried and the report adds a `carry_refused` problem.
  Dropped `extra.*` answers are `_specify.unresolved` carry blocks: write
  and bulk defaults refuse until the requirement is answered again or its entry removed.
- Diff refuses stale answer evidence with exit 2 and asks for the matching old part,
  instead of suggesting `diff` again while already comparing revisions.
- Diff folds a thread's own `thread manufacturing` note into its thread item when
  owner id, faces and drawing wording agree. Added, removed and changed threads
  appear once; manufacturing-only edits still change the thread item with its
  drawing wording. Other manufacturing notes remain separate across native, CLI,
  WASM and Python diff.
- Analysis `existing` records (and Python `ExistingPmi`) mark a basic dimension with
  `basic: true`, as does the scene's `specify[id]` metadata, and diff words add ` (basic)`.
  Basic dimensions such as cadgen's "theoretical" 30 and 50 on the PMI plate were read by
  haecceity as basic but reported as plain untoleranced dimensions.

### WASM API

- Add `IntentEngine.exportAnswers(answers: string): string` for complete, deterministic
  answer sidecars with geometry evidence; incomplete sets and carry blocks throw.
- Add `AnswerFileMetadata` for optional `_specify.evidence` and `_specify.unresolved`
  in answer maps; default acceptance and writes enforce carry blocks and face evidence.
- `PmiSceneMetadata` adds optional `basic: true` for a basic (theoretically exact) dimension.
- Add `WriteReport`, `GeometryCarrierExemption` and `PreservedNormalization`
  interfaces, with optional `geometry_carrier_exemptions`, `presentation_warnings`
  and `preserved_normalizations` report keys. Expose optional `PmiSceneGraphic.leader`
  in millimetres.

## 0.1.8 (2026-11-02)

### Added

- Preserve answered and imported limit dimensions through STEP, resume, scene labels and
  diff reports; size and distance answers accept lower/upper slash bounds. Analysis and
  Python existing-PMI records expose optional absolute limits alongside derived deviations.
  Size write reports now show explicit ± and signed deviation bands as well as fits and limits.
- Offer ISO 2768 f/m/c/v × H/K/L combined general-tolerance classes and round-trip their
  geometric class, retaining the ISO 2768-m default and existing linear tables.
- Add the shared text-to-cad PMI plate from pinned cadgen 0.8.3 exports, with
  regeneration source and MIT attribution. Tests cover Specify-authored PMI,
  schema-3 face names, all 16 answers surviving thickness/bore edits, and the
  current added-hole result: 12 attached, four explicitly unresolved after
  cadgen renames supports. Verify written face names and AP242 PMI anchors.

### Changed

- The Python package's links and the step-diff README point at draftwright.io; the step-diff
  handoff accepts `/diff` from both draftwright.io and editor.draftwright.io (#108, #112).
- Store supplied answers in Add mode beside foreign PMI. Resume keeps unmarked PMI in
  `existing`; mixed rewrites replace only Specify's provenance-marked requirements and
  preserve their characteristic numbers while retaining foreign entity bytes. Scoped saves
  supersede stale legacy answer frames without removing their unmarked records.

### Fixed

- An intent no longer lists the file's own stated dimensions as requirements. The shared
  planner still uses them, so General guesses stay off those features, but the file's PMI
  stays the characteristic: on NIST CTC-01 the editor showed every toleranced hole twice,
  once with Specify's bare nominal. Written STEP bytes are unchanged.
- Answered diff scenes remove replaced file identities together with their PMI
  rows before merging retained CAD requirements, keeping semantic links and old
  callouts consistent with each scene's own document.
- Every diff pairing pass checks requirement kinds and known measurement roles,
  including number and id matches. Thread callouts cannot pair with location
  dimensions; location roles follow the part's rotation during comparison.

## 0.1.7 (2026-11-02)

- Diff retains uniquely matched planned dimensions when their target/reference
  supports grow, after exact-face matches and before kind fallback. Measurement
  roles distinguish existing bore/pitch/location requirements from new counterbores.

- Diff pairs fresh-numbered plans by requirement/geometry identity; only continued
  characteristic-number histories give numbers priority. Thread manufacturing notes
  show drawing wording, and semantic-only attribute notes, knurls and finishes show
  their values.
  WASM assembly diff accepts per-part `acceptDefaults` maps and names the part and
  question id when a nested answer is invalid.

- Prefer an exact tap-drill match over an ambiguous smaller clearance screw when suggesting a hole function; accepted tapped holes carry thread semantics without a tap-drill fit. Document and type additive haecceity polyline roles and text cell boxes (pass-through from v0.4.4).

### Fixed

- `presentation.semantic_ids` lists only the PMI document's own ids again. The
  `part.material` alias stays in `items` and `specify`, but no longer appears in
  `semantic_ids`, where consumers that cross-check it against the PMI refused the
  whole drawn PMI whenever a material was answered.

### Added

- Diff reports optionally include the exact compared `pmi.scenes` through Rust,
  CLI `--pmi-scenes`, WASM and Python. Requirement items add differing `old_id`
  and per-side mesh face anchors, including semantic-only requirements. Revision
  PNGs draw changed/added presentation callouts and translucent removed ghosts,
  framing their supplied geometry alongside existing geometry change colours.

- For #79: opt-in assembly BOM writes via explicit `bom.*` answers or `--bom` / API
  acceptance. Optional questions expose suggestions, never ordinary defaults. Assembly
  analysis adds a sourced `bom` row using its existing parse. Separate occurrence UDAs
  preserve older-engine resume; explicit answers override current export data, accepted
  suggestions do not. Geometric item history tolerates fingerprint drift, small parts
  and stable duplicate ordering; removed numbers are retired. Read through Rust, CLI,
  Python and WASM. See [BOM storage and numbering](docs/bom.md).

- Regression coverage for #89 using FreeCAD's attributed CC-BY-3.0 hex standoff:
  AP214 `PRODUCT_TYPE` upgrades to `PRODUCT_RELATED_PRODUCT_CATEGORY`, preserving
  every other original entity byte, and written PMI/answers read back. Add the
  attributed LM10UU fixture to cover independent size supports and unchanged resaves.

### Changed

- Diff reports describe requirements in Markdown and JSON summary text, naming the
  changed feature and its requirement notation when review is needed. STEP diff
  comments omit the JSON payload and flag differing committed sidecars in one
  line, with a 3D review link for public repositories. `answers.json`, JSON keys
  and verdict meanings remain unchanged.

- Refresh the numbered M2 presentation fixture and four distinct no-BOM write
  hashes for v0.4.4's added thread ink and neighbouring callout placement.
  Legacy semantic/part-setting comparisons and all six exact API/CLI byte
  comparisons remain enforced; neither the old semantic inputs nor recognition
  expectations change.

- Keep exact tap-drill defaults and their exact-value guards after the main merge:
  five frozen rule cases (CGB202, CGB217, CGB243, NIST CTC-04 part 0 and FTC-10)
  gain thread/depth answers and dependent ordering; thirteen CLI envelope entries
  carry the same reason without wildcard cases or paths. Explicit-clearance fit
  tests still choose clearance. Fresh-number order checks replace only the
  former tap-drill size with its thread; CGB243's obsolete General-size conflict
  disappears while its written count is unchanged.

- Move quiddity/haecceity (native, WASM and the Python binding) to v0.4.4
  (`53cf3604`), including thread callouts, polyline roles and text cell boxes. The pin checker requires the same release. Reader binding advances
  to `haecceity-pmi-read/14` for datum-constituent identity (#173); the packaged
  `haecceity.pmi/1` schema is byte-identical to upstream and remains unchanged.
  Upstream #171 improves callout/frame placement and label packing; #172 bounds
  generated STEP string literals and chunks long descriptive values. Recognition /6
  and fingerprints /3 are unchanged.
- Read haecceity #172's marked ordered text chunks when recovering saved answers
  and carried application payloads. Previously a long saved answer failed write
  verification after the kernel bounded its strings; legacy single strings remain
  readable. Regression coverage checks long-answer resume/resave and rejects
  unmarked, unordered or cyclic compounds.

- For #163: live PMI scenes combine accepted part settings, imported semantic notes and
  material in one GENERAL NOTES block, replacing the file block in the scene while
  lossless writes keep its records. Reopened appended files also draw one block.
  Part-level edge-break prose answers `part.edges`
  as written. Feature notes retain their owner; haecceity generates their fallback ink
  together with the combined block and owns all placement. Rotated-part regression
  checks use the notes plane. File callouts
  report file source and material DMIAs link through `part.material`.

- For #75, written hole sizes, pattern
  origins/pitches and prismatic plane levels/extents follow the shared planner.
  Inspection plans contain fewer rows: the default cross-engine plate changes from
  21 dimensions / 28 characteristics to 12 / 19. The raw all-General planner has
  11 quantities; Specify adds two offsets with distinct Basic/General contracts
  and omits the drill already carried by the thread.
  Existing numbers win; removed rows retire permanently and the write report
  lists their numbers. On the frozen pre-planner
  plate, numbers **6–11 and 21–26** retire. New requirements allocate above the
  previous high-water mark. Deferred feature owners retain their existing path.
  Locations require real face supports; thread drills and duplicate legacy spans
  are stated once. Answered fits and Basic locations retain their contracts, including the radial
  bolt-circle diameter belonging to a position frame.
  Determined enlargement depths are reference dimensions. Unknown-bottom depths
  and bounded shoulder stations that lack unambiguous semantic supports are
  reported instead of adding inspection constraints; physical-plane witnesses
  keep their legacy path.
  General-tolerance range selection uses the same six-decimal nominal as the
  written dimension, keeping boundary values stable under rigid moves. Source
  metadata for newly shared dimensions names their complete measured target.

- For #79: record the additive assembly `analysis.bom` field in the per-part oracle
  ledger, preserving all legacy layout/value assertions and opt-in write behavior.
  Review the three `--bom` CLI usage/help departures with exact text assertions;
  retain the datum-origin snapshot and revalidate ordinary write bytes against main.

- For #79: preserve opt-in BOM alongside shared planner dimensions; ordinary writes
  are checked byte for byte against main 8d5a040 through the CLI and API.

- Earlier v0.4.2 upgrade (`d7112fd`), retained as recognition evidence:
  Recognition /6 and fingerprints /3 stay unchanged; turned steps with spanner
  flats, grouped interrupted torus fillets and unproved corners follow upstream #167.
  PMI now repairs reversed bounds and datum-feature child aspects (#168), and
  duplicate source identifiers and incomplete non-runout zones (#170).
- Refresh the packaged PMI schema for optional per-item `identifier` values.
  The documented reader binding moves from `haecceity-pmi-read/11` to `/13`
  because #168/#170 change readings and findings; Specify always rereads STEP.
- Rejudge the frozen-Python recognition ledger for v0.4.2's grouped interrupted
  fillets and omitted unproved bevel corners. Retain 192 retired paths as resolved
  assertions and add 266 exact case/path judgments, with a native torus audit of
  all 44 changed groups (220 patches); do not regenerate the Python captures.
  Inventory tests count torus patches, retaining their original coverage thresholds.
- Revalidate v0.4.2 after merging #91's planner dimensions and #94's opt-in BOM.
  Regenerated cross-engine byte goldens and independently recaptured Python readings
  remain unchanged from main, including both refusals. The pin checker now requires
  v0.4.2 as well as matching native/WASM manifests.

### Fixed

- For #96: give characteristic-history schema 2 an explicit text vocabulary, independent
  of Rust Debug and generated planner IDs. Keep fit classes, modifiers and values out of
  identity; compare temporary matching hints as typed values. Pin readable keys and
  preserve all six numbers when upgrading a file written by the v0.1.6 engine.

- For #95: keep characteristic numbers through tolerance value and material-modifier edits,
  so diff reports one changed requirement without a spurious renumbering. History schema 2
  uses structural requirement identity; schema-1 files retain their numbers and high-water
  marks on migration. Removed numbers stay retired.

- The step-diff Action's "answers carried" block hides Specify's own `_specify*`
  records (such as `_specify_characteristic_numbers`) at any depth. They stay in the
  committed answers file.

- Remove the temporary LM10UU writer adjustment: haecceity #173 now preserves
  separately sized datum constituents itself. Replace the retirement guard with a
  direct upstream write/read regression for the three Ø19 lands and the whole
  datum A. A structural v0.4.2 workaround baseline checks all dimensions, tolerances,
  datums and the characteristic count, independently of STEP IDs and presentation.

### WASM API

- Add optional `polyline_roles` and text-placement `cell_box` declarations for host-font presentation rendering; pass through when supplied by haecceity.
- `diff` accepts an optional seventh `scenes` boolean. `DiffPmi.scenes` contains
  `{old: PmiScene, new: PmiScene}` when requested; `PmiItemChange` adds optional
  `old_id` and `faces: {old: {face: number}[], new: {face: number}[]}`.

- `pmiScene` exposes the scalar material through the `part.material` companion alias
  in `presentation.items`, `semantic_ids` and `specify`; the upstream semantic material
  field is unchanged. Reviewed scenes alias every part note to one shared graphic.

- For #75: live analysis snapshots carry optional shared-planner input and stored
  dimension contracts. Planned scene dimension IDs include stable face-derived
  roles; pitch callouts use interval counts and datum members leave group counts.

- For #79: add static `IntentEngine.bom(bytes)` returning sourced assembly BOM JSON;
  optional fourth `writePmi` argument explicitly accepts BOM suggestions. Omitted/false
  preserves the ordinary PMI write. BOM analysis questions are optional suggestions.

- Add optional `PmiSceneItem.identifier` for the source characteristic number;
  references continue to use the unique `id`, including when identifiers repeat.


## 0.1.6 (2026-11-01)

On quiddity/haecceity 0.4.1. Adds answers keyed by authored STEP face names (#87, cadgen's `f:` names), adopts 0.4.1's presentation (callouts by their features, one numbered GENERAL NOTES block, plane views, `stroked` text), adds `PmiScene` TypeScript types, and builds the Linux command line against glibc 2.28 so it runs on Amazon Linux 2023 and other older distributions. Feature-on scenes and written STEP layouts change with the new presentation. Named parts store answers schema 3; unnamed parts are unchanged.

### Changed

- Compare and label each part note by its semantic wording, so a change
  within the shared GENERAL NOTES graphic leaves other note requirements unchanged.
- Pin quiddity and haecceity to v0.4.1. Recognition `/6` and fingerprints `/3`
  stay unchanged. Adopt regenerated ladders/callouts, one numbered GENERAL NOTES
  block, generated plane views, AP214 PRODUCT_TYPE upgrades, panic isolation and
  graphical callout reading; feature-on scenes and written STEP layouts change.
- Build the Linux CLI against glibc 2.28 using pinned Zig/cargo-zigbuild tools;
  check its symbols and revision smoke on Amazon Linux 2023 and AlmaLinux 8.
  Release asset names and archive layout stay the same.
- Preserve optional text-placement `stroked` flags in PMI scenes; prune saved-view
  references when graphics are filtered or replaced, removing empty views.
- For #87: only unique names in the authored `f:` namespace become
  face identities. Shared names and generic/class labels (including singletons)
  retain geometric evidence and schema 2 when no usable identities remain. Omit
  unusable labels from analysis; retain the full oracle comparison unchanged.

### Added

- For #87: carry authored STEP face names in analysis and stored-answer schema 3.
  Resume and diff match names exactly before unnamed geometric supports; missing or
  duplicate names leave answers unresolved. Unnamed parts retain schema 2 and their
  existing bytes. See [face-name compatibility](docs/face-names.md).

### WASM API

- Add optional `PmiSceneMetadata.notation` for individual semantic note labels;
  shared presentation graphics retain their render-once identity and geometry.
- Add `PmiScene` JSON result interfaces for both `pmiScene` entry points, including
  semantic rows/ids, graphics, optional `stroked` text placements, planes, views and
  Specify statuses. Document parsing and rendering; the wire return remains a string.
- For #87: snapshot faces add optional `name`; evidence adds schema 3 `face_names`
  and optional mixed-part `geometry`. Add descriptive `AnalysisFace` and
  `AnswerEvidence` JSON types; existing methods and answer shapes are retained.

## 0.1.5 (2026-10-31)

On quiddity/haecceity 0.2.8. Adds `pmiScene` (one PMI scene for the editor's Specify, diff and viewer), rebuilds `diff`'s PMI section on haecceity PMI with characteristic numbers, records dimension origins (#77), and adds `pmi_scene` and `api.diff` to the `specify-core` Python package. `diff`'s `pmi.stored`/`pmi.existing` are deprecated in favour of `pmi.items`. The WASM ceiling is now 15,000,000 bytes.

### Changed

- Revision PMI reports compare haecceity semantic requirements and full notation,
  with `pmiScene` ids/statuses and inspection numbers, geometry-derived dimensions,
  foreign PMI in resumed files, and support matching across face splits. Add
  `pmi.items`; retain deprecated `stored`/`existing` for one release. Numbered
  removals read “retired”; Markdown lists changes in inspection order.
- The reviewed WASM size ceiling is raised from 12,980,000 to **15,000,000** bytes (maintainer, 2026-10-31), after `pmiScene` measured 12,903,620 bytes.

### Added

- For #142: native `pmi_scene::Scene` and raw-byte `pmi_scene`, Python `pmi_scene`
  and bundled `specify_core/schema/` JSON Schemas. Scenes contain haecceity's
  semantic/presentation documents plus Specify status, question, number, origin/source.
  Requirement-based Specify ids survive reviews; face anchors match mesh indices.
- The Python package `specify-core` on this engine (`crates/specify-core-py`): specify-core's
  Python API and the `specify-core` command line, with no Python dependency; abi3 wheels for
  CPython 3.12 and later, built and published by `.github/workflows/python.yml`. See
  [docs/python.md](docs/python.md#the-python-package).
- Its PyPI page (0.1.4.post1, packaging only): a README for users, with examples checked
  against the published package, plus project links, keywords and classifiers.
- For #77: each written size/location dimension records its origin and stable geometric
  source as a CAx-IF UDA on the dimension itself. Native PMI/analysis and WASM snapshots
  expose stored metadata; accepted defaults count as requirements and kept foreign PMI
  remains byte-identical. Edition-1 writes upgrade the header to AP242 edition 4.
  See [dimension origin and source](docs/pmi-origin.md).

### WASM API

- `diff` reports add `pmi.items` with ids/numbers matching `pmiScene`; export
  `PmiItemChange` and `DiffPmi` TypeScript interfaces. Python adds `api.diff`
  returning the same selected-part report plus Markdown.
- Add `IntentEngine.pmiScene(answers)` on the open part session (including `openPart`)
  and `pmiScene(stepBytes, part?)` for view-only As Drawn PMI without an interview.

### Fixed

- PMI scenes resolve part-setting questions from the rules table and writer's kind
  mapping, including `part.coating`. Feature-owned thread/knurl attributes inherit
  their requirement's question/status; supporting rows have no interview overlay.
  Pattern counts apply only to sizes, locations and tolerances, never datums.
  Foreign numeric ids become characteristic numbers only with Specify history.
  Python scene answers use the same input validation as WASM.
  General locations without a feature id use their face supports for stable identity.
  Locations shared by a datum member and its pattern keep their question identity;
  repeated measurements retain distinct characteristic numbers through STEP readback.
- Scene metadata/history ids follow the requirement owner and property name across
  answer changes. Foreign datum identities and file callouts are reused during a live
  review, including when adding a control; saved views and planes survive the merge.
  Part-default surface finishes retain their #65 characteristic number in live and stored scenes;
  their question and the edge-condition question use `part.surface_finish` and `part.edges`.

### Changed

- Upgrade quiddity/haecceity to **v0.2.8** (`840b2ad`). Scene export uses only the
  serialise-only `json` feature in native, WASM and Python; no JSON import API is exposed.
  Presentation retains text placement, plane/graphic ids, saved views and datum links.
  Package schemas match v0.2.8. Written mass units use conversion-based gram per
  CAx-IF Annex C.1. Existing Specify STEP goldens remain byte-identical: its material
  writer supplies no density and foreign density records are preserved. Recognition stays unchanged.
- Upgrade quiddity/haecceity to **v0.2.7** (`eaa7762`); recognition stays unchanged.
  Writer expectations change for slash-separated deviations and notes/frame placement.
  Remove the blank-note drawing workaround: literal blank rows now write valid STEP directly.

- Upgrade quiddity and haecceity to **v0.2.6** (`b9addd9`, quiddity-rust#137/#135),
  including native, WASM and Python. Written STEP now carries dimension and tolerance
  callouts, ISO 1302 face surface symbols and a `General notes` block for part settings.
  Multi-face aspects are composite, locations reference their own aspects, and a datum
  feature that also has a size uses separate datum-feature and dimensional-size entities.
  Presentation stays enabled; optional F3D import stays off. Recognition schema 6 and
  fingerprint format 3 are unchanged.

## 0.1.4 (2026-10-30)

### Added

- For #65: stable per-part characteristic numbers in standard AP242 `ID_ATTRIBUTE`s,
  with a persistent high-water mark that retires removed numbers. PMI/analysis and WASM
  snapshots expose file numbers; answer revision carry preserves them through quiddity's
  correspondence. General dimensions written as PMI are numbered; rows without an entity remain unnumbered.
  A part's first numbering follows inspection order: datum letters, then front/top/right view
  and row-major face position, with size/location/control ties; face finishes, threads and
  knurls share that walk and unpositioned defaults go last. Later additions append above the
  high-water mark. See
  [characteristic number storage and allocation](docs/characteristic-numbers.md).
- The STEP states every dimension a drawing would (#63): the writer writes the dimensions the
  general tolerance covers (plain sizes, plane levels and hole locations, `general.rs`) with
  their nominal alone, under the general tolerance written for the part. A part located by ±
  dimensions now carries its hole locations. They are counted in one report line,
  `N dimensions under the general tolerance`. A part with PMI from elsewhere gets none (its
  own dimensions stand), and a datum's own faces get no size (its datum stays a plain datum
  feature). Read back, Specify's own nominal-only dimensions settle no question.

### Fixed

- For #67, revision reports describe an added turned end chamfer with its size and
  boss context. Retained supporting surfaces and boundary edges distinguish trimmed
  flat centroids from real moving or removal. Raw recognition, correspondence and answer migration are unchanged.

### Changed

- Relicensed from AGPL-3.0-or-later to **Apache-2.0** (`LICENSE`, `NOTICE`, both crates'
  `license` fields), matching quiddity and haecceity.

- Upgrade quiddity and haecceity (native and WASM) to **v0.2.5** (`6110b4c`,
  quiddity-rust#134). Boss heights and free ends include their own convex end chamfers
  and rounds; edge-treated plates stay plates, and inside turned fillets are described
  as concave. Saved boss answers retain their face targets; revision migration still
  reviews changed dimensions. Recognition schema 6 and fingerprint format 3 stay unchanged;
  optional F3D import stays off. Plate centre coordinates use the same six-decimal mm
  publication as face centroids, keeping native and WASM snapshots consistent after
  projected edge strips are restored.

- Upgrade quiddity and haecceity (native and WASM) to **v0.2.4** (`2f6b3a6`): haecceity's Add
  shares the face usages a file's location dimensions hold, so PMI added beside them no longer
  breaks `item_identified_representation_usage.UR1` (quiddity-rust#132).

- Upgrade quiddity and haecceity (native and WASM) to **v0.2.3** (`ced75a5`).
  Analyses and revision reports describe turned bodies, annular face grooves (rim
  diameters, depth and wall angles), cylindrical profile surfaces and concave fillets,
  including spherical inside corner caps. These families follow the existing body,
  groove and surface rules without additional interview questions or duplicate PMI.
  Full-length turned ODs are no longer bosses; their external cylinders retain the
  existing OD datum defaults. Saved answers on a removed boss remain
  visibly unresolved for review and cannot migrate to another family. Recognition
  schema 6 and fingerprint format 3 are unchanged; optional F3D import stays off.

## 0.1.3 (2026-10-29)

### Added

- `specify-core diff` compares two revisions of an assembly with no `--part`: its parts paired
  by name, a parts table of those changed, added, removed, placed a different number of times or
  moved, each changed part's own report, and a picture of the whole assembly coloured by part.
  Answers are by part name; a single part's answers are taken as its part's when its file
  becomes an assembly. `--viewer URL` links each changed part to the /diff page with
  `&part=NAME`. A single part's report is unchanged (`docs/diff.md`, "Assemblies").
- The STEP diff action compares assemblies: one comment with the parts table, a section for each
  changed part, the assembly's picture and a /diff link for each changed part.

### WASM API

- `diff` compares two revisions of an assembly part by part: `{report, markdown, parts}`, each
  changed part with its own `markdown` and `view`. Its signature is unchanged.

## 0.1.2 (2026-10-29)

### Changed

- Upgrade quiddity and haecceity (native and WASM) to **v0.2.2** (`e58d174`). Deep
  hole-entry steps are counterbores; multi-step holes retain their outer counterbores and
  holes with different outer steps get separate questions. Tangent convex rounds are
  fillets at any wall angle (up to a 135° sweep), while bend skins and false rounds are
  no longer fillets. Failed recognition proofs stay refusals, never question targets.
  Recognition schema 6 and fingerprint format 3 are unchanged; optional F3D import stays off.

- The reviewed WASM size ceiling is raised by 10%, from 11,800,000 to 12,980,000 raw bytes,
  after the revision-report work measured 11,807,493 in CI.
- The revision report says complex changes plainly (#56):
  - a hole pattern laid out again (another count, circle or spacing) is one line, the old
    pattern become the new (`pattern of 4 × Ø6 … → pattern of 5 × Ø6 … on a Ø48 circle`),
    its holes' own pairings folded into it; same-place folding uses 10% of the smaller
    feature's radius (pattern circle radius or member spread), with a 0.1 mm floor, so a
    large part does not make distant small holes into replacements;
  - a hole that became another kind of hole in its place reads as that (`Ø6 × 10 through
    holes → Ø6 through holes, counterbored Ø12 × 3 deep`), not as removed and added;
    counterbores, countersinks, spotfaces and outer steps include their sizes in hole and
    pattern descriptions;
  - what a feature borders is not a change to it, and neighbourhood signatures are never
    shown; when unchanged bevels continue tangentially round new fillets, anchored to carried
    old chamfer faces, the report says `2× chamfers now run round the new fillets`, rather than
    counting the extra faces as chamfers added; separate or resized chamfers remain changes;
  - a feature recognised twice (a pocket by its depth and by its section) is one line, in plain
    sizes, not `section.sides.2`;
  - when the whole part moved, the report says so: `The whole part moved between the revisions
    (turned 90° about Z, moved X +8, Y +15, Z +3)`; half-turns recover their axis from
    the symmetric part of the rotation, where the skew part vanishes;
  - a slot is named by its size (`16 × 6 × 10 slot added`).
- A report feature's `class` can be `replaced`, with `became`: the new feature in words; or
  `continued`, with the chamfer's extension records in `candidates` and their faces in the view.

## 0.1.1 (2026-10-27)

### Added

- The STEP diff action's picture links, in a public repository, to draftwright.io/diff, which
  compares the two revisions live in the browser and shows the part in 3D.
- The WebAssembly `diff`'s `view` has `changes`: the report's "What changed" lines in order,
  each with its features and their faces on the new part and the old, so a viewer can link the
  lines and the faces.

## 0.1.0 (2026-10-27)

### Added

- The STEP diff action (`step-diff/`): one workflow step, `uses:
  pzfreo/specify-core-rust/step-diff@main`, that runs `specify-core diff` on each STEP file a pull
  request changes and keeps one comment up to date with the report, its picture and the answers
  carried.

### Changed

- The README describes Specify as it is now, with install steps for the release binaries;
  `docs/diff.md` explains how revisions are compared and answers carried, and
  `step-diff/README.md` is a guide to the action. The library API moved to `docs/library.md`
  and the Python engine's history and differences to `docs/python.md`.
- quiddity and haecceity are pinned to quiddity-rust's `v0.2.1` release (`37df6a0`), from
  `v0.2.1-alpha.1`. The release changes no library code, so recognition (schema 6), fingerprints
  and answer IDs are unchanged.

### WASM API

- `diff(oldName, oldBytes, newName, newBytes, answersJson, title)`: `specify-core diff` in the
  browser, returning the report, its Markdown and `view`, the meshes and face classes a viewer
  draws the change with (`revision::view`, `session::diff`). For draftwright.io's STEP diff page.

## 0.1.0-alpha.9 (2026-10-26)

### Added

- The `specify-core` command line for Linux (x86_64), macOS (Apple Silicon) and Windows
  (x86_64), attached to each release (`.github/workflows/cli.yml`), each built, tried on a
  revision and checksummed.
- `specify-core diff OLD NEW --answers A -o DIR` (`revision::diff`, `revision::picture`):
  answers carried to a new revision of the part through quiddity's correspondence, where
  `resume::rematch_answers` leaves every feature and datum answer unresolved once the face
  evidence differs. Each answer's faces are mapped and the answer moved to the feature of its
  family holding them; orphaned, ambiguous, unmatched and stale answers are left unresolved
  with their value and reason, never guessed. The report lists changed features, answers to
  check (carried to a feature quiddity reports changed), new questions and new review problems,
  as JSON and as Markdown for a pull request comment, and `model.png` draws the new part
  coloured by what changed. A Rust-only command, left out of the Python-parity top-level help.
- For #2, `api::parts_of(file)` lists a `part::File`'s parts as `api::parts` lists a path's
  (`api::parts` now goes through it), and `carried::part_payload(bytes, part, name)` reads a
  payload written on one part of an assembly.

### Changed

- CI: cache Rust builds and check CLI/library composition on named wrapper cases; use
  a shared named corpus subset (`SPECIFY_CORPUS_ALL=1` opts into the full sweep locally).
  macOS PRs build all tests and run floating-point checks;
  main, manual runs and `release*` PRs keep the full suite, as Linux does on every run.
- Upgrade quiddity and haecceity (native and WASM) to **v0.2.1-alpha.1** (`7291435`),
  retaining recognition schema 6 and fingerprint format 3. The feature picker gains
  annular grooves, semicircular blind slots, sharp/rounded V-channels (`trough_radius`)
  and rectangular through-notches. Drill-point holes include their tip cones, rectangular
  slots their end walls, pockets more of their proved boundaries, and polygonal bosses
  their free-end caps. Slot end planes use the actual claimed walls so questions, datum
  defaults and written PMI remain correct under rigid motion.
- Adopt quiddity #91's outline-based roll: `golden_oriented_slots` and its captures and the
  17-degree slotted assembly return to the plate's file axes and four-wall slots; cgb241
  returns to file axes with face 47 an R23 blend; cgb217 uses a 13.07-degree frame with
  all sixteen R1 rounds classified as blends. Saved answers on verified unchanged geometry
  follow unique same-family supports as cones/walls are added; ambiguous or missing supports
  stay unresolved with their values. Without face evidence, changed IDs remain unresolved,
  and automatic/manual provenance follows each answer. Malformed assembly cycles and
  nesting deeper than 64 are refused as a whole by haecceity.
- `revise` is now `specify-core diff` (`revision::diff`): it says what changed between two
  revisions as well as carrying the answers.
- `diff` compares PMI (`Revised.pmi`). Without `--answers` it reads the answers Specify wrote
  as PMI in the old file (`pmi.answers_from`: `given`, `stored` or `none`); where the new file
  holds Specify's PMI too, each answer it differs on from those carried is listed
  (`pmi.stored`); a new file without it is said to need writing. The files' own PMI (from CAD) is
  matched through the faces and each dimension, tolerance, datum or note added, removed or
  changed is listed by the feature it is on (`pmi.existing`: `Ø7 × 10 through hole: flatness
  0.2 → 0.1`). The summary counts the changes to the PMI.
- `diff`'s report on a real part: the summary names features first and counts the rounds and
  surfaces that follow them (`2 holes changed, 8 rounds and surfaces with them`); a freeform
  surface is `reshaped`, not its control points; a move is the component a person sees (a
  round riding a drafted face moves `Z +2`, not `X +0.1, Y +0.1, Z +2`); and an answer on a
  pattern is listed to check when its holes change.
- `diff`'s report reads as a person would describe the change. The summary leads with what
  changed (`2 holes removed.`). A table gives the part's volume, area, bounding box and face
  count before and after. Each feature is named as a drawing names it (`Ø5 × 30 through
  hole`) and placed by the side of the part it is on, the boss it sits in and its offset from
  an axis or corner (`FeatureChange.what` and `.place`); alike features changed alike read as
  one line. Answers are listed by their question, and an answer on a removed feature says
  which feature went (`Revised.measures`, `Unresolved.question`, `Check.question` are new).
- For #2, `writer::write_bytes` and `write_bytes_with` take a part of an assembly (from
  `part::File::load`), as `write_parts_bytes` does: the other parts, their placements, PMI and
  stored answers are kept. They no longer refuse a `LoadedPart` whose `part_count` is not 1.
- For #2, extra attributes (`write_bytes_with`, `write_with`, `write_parts_with`,
  `write_parts_bytes_with`) are written on one part of an assembly, on its product definition,
  and verified like the rest. Several parts written together with extras are refused
  (`extra attributes are written on one part: write one part of an assembly at a time`), no
  longer every assembly.

### WASM API

- For #2, add static `IntentEngine.parts(name: string, bytes: Uint8Array): string` and
  `IntentEngine.openPart(name: string, bytes: Uint8Array, part: number): IntentEngine` (Rust:
  `session::Session::{parts, open_part}`). An assembly's part, or a part placed more than
  once, opens; its `writePmi` writes that part into the original file, keeping every other part
  and placement byte for byte, and `payload` reads the payload on that part. The constructor
  is unchanged for a file of one part used once and still refuses other files, its messages
  now naming `openPart`. `snapshot().provenance.part` is the part opened (0, as before, from
  the constructor). Existing calls are unchanged.

## 0.1.0-alpha.8 (2026-10-25)

### Added

- For #3, retain the existing turned-diameter ISO 261 thread choices (coarse and fine)
  alongside fits and knurls, and include both 0.05 mm match boundaries despite floating
  point subtraction noise. Otherwise no thread choice is offered. Verify typed/selected
  STEP equivalence and native/WASM exposure.
- For #21, expose blind tapped holes' minimum full-thread depth as an editable text
  question in mm, with the computed default visible. An answered tap retains its inline
  or computed manufacturing depth; optional edits override it, remain unrounded, reach STEP PMI and
  resume from saved answers. Through holes and unknown drill depths have no depth question.
- For #35, `resume::rematch_answers(loaded, features, answers, evidence, automatic)` matches
  answers held outside the STEP (a saved project's) to the part as now recognised, with the
  same face-support rule as answers stored in a STEP. Callers keep `resume::evidence(loaded)`
  (`{schema: 2, face_count, faces}`) with their answers. Legacy projects without saved face
  evidence (and schema 1 exports whose fingerprint can't be reproduced) resume with their
  answers matched by feature ID (a datum kept when its faces exist), the rest `unresolved` with their values, and `unverified` says so. Evidence that
  contradicts the part still leaves every answer on a feature or a datum (including
  `datum.X.flatness`/`.control`) `unresolved` with its value; only `part.*` answers are kept
  then. `automatic` marks answers the default path gave and returns their IDs renamed.
  New public
  fields `UnresolvedAnswer.automatic`, `Resumed.unverified` and `Resumed.automatic` break Rust
  struct-literal callers. See `docs/design.md`, "Saved answers across kernel upgrades".
- For #35, `carried::attributes(source, name, value)` stores an application's named JSON
  payload in the STEP for `writer::write_bytes_with`, with a `specify-core original` record.
  `carried::payload(bytes, name)` reads it back, and `carried::original(bytes)` gives back the
  part first written from, verified by its sha256. The payload's encoding is the editor
  project's, so files written either way are read either way. Only an item in a user defined
  attribute is read as a payload. The core sets no payload size limit; callers set their own.

### Changed

- Pin quiddity and haecceity, including WASM, to tagged **v0.2.0-alpha.2**.
- Adopt recognition schema 6 (#92): publish file-coordinate records, accept measuring
  axes as letters or vectors, and derive slot/channel end planes from the record's own
  origin and distances. Merge oriented slots/chamfers/patterns into the ordinary families;
  vector axes and exact converted extents replace the old direction fields. Remove the
  typed view and `_local`/`_frame`; recognition provenance is never geometry.
  All three golden 30° slots and their six end planes retain questions, defaults and
  written PMI through a 30° Z rotation/translation and a generic rigid rotation; end-wall
  agreement is within 0.000003 mm. Golden's slot-pattern direction is exactly −X.
  The formerly oriented mfcadpp/10252 chamfer remains one feature on face 2, with its
  18.694-mm overlapping run, 0.54-mm legs and 45° angle.
- Kernel frame-vote corrections (#81) recover fillets: cgb217 **6 → 14**, CTC-02 AP242
  **3 → 20**. With the concavity correction (#89), cgb202 is **272 → 279** (16 recovered
  convex fillets, nine previously reported concave fillets removed). CTC-02 AP242 gains
  **4 pockets** and step levels **2 → 13**; its four former risers disappear. Ambiguous 49.5-mm hole rows
  are no longer patterns (#82). Symmetric countersink seats stay linked (#83), and plate
  boundaries retain their original planes (#84/#85). Fingerprints remain version 3.
- Preserve old-kernel saved-answer fixtures with **13 / 37 / 34 answers** for oriented
  slots, cgb217 and CTC-02 AP242. Resume checks require each value to reattach by geometric
  support or remain open with its original ID and reason, never disappear. Golden's 13
  answers are part/datum settings and resume unchanged; none is keyed to an oriented slot.

### Fixed

- For #35, schema 1 answers saved by the pre-alpha browser writer resume again under
  quiddity v0.1.1. That kernel gives some zero centroid components the other sign, so their
  schema 1 hash cannot be reproduced. Such payloads in this port's attribute form now resume
  without face evidence, with their answers matched by feature ID, an
  `analysis.resume.unverified` reason, a warning and a `saved_answers_unverified` review
  problem. Rewriting stores schema 2.
  Python-written schema 1 files still open as foreign files (Q14).

### WASM API

- For the kernel upgrade (#92), `snapshot().analysis.features[*].record` uses schema-6
  file-coordinate measurements. Axis fields accept letters or unit vectors. Converted
  records carry a shared `origin`, including when their axes mix letters and vectors;
  `_local` and `_frame` are removed. Oriented families merge into `slots`, `chamfers`
  and `slot_patterns`; formerly oriented IDs change to those families, and optional
  plain-record fields can be null. Method signatures do not change.

- For #3 and #21, editors use the existing question/choice/default structures and unchanged
  JS/TypeScript signatures. Render `hole.full_thread:<feature>` as a text question; its
  string default is drill depth minus three pitches, rounded down to 0.5 mm (at least one
  pitch), or the inline depth. Submit a positive mm value that leaves three pitches, or
  use `acceptDefaults`. The depth is an optional `refine` question, excluded from `open`:
  an answered tap keeps its inline or computed depth in preview and written PMI even
  without a depth answer. Merely showing the depth question adds no accepted answer.
- For #35, add `IntentEngine.rematchAnswers(answers: string, evidence?: string | null,
  automatic?: string | null): string` and `IntentEngine.evidence(): string`. Editors keep
  `evidence()` with saved answers and use `rematchAnswers` instead of setting aside answers
  by a list of answer kinds. Without evidence answers are matched by feature ID; with
  evidence that does not match every answer on a feature or a datum is returned in
  `unresolved` with its value, not in `answers`. See docs/wasm.md, "Answers
  saved outside the STEP".
- For #35, `IntentEngine.writePmi(answers, project?, payload?)` takes an optional third
  argument, `{name, value}` JSON, carried in the STEP as base64 JSON under `name`. Give the
  project or the payload, not both. Either now also records the original part. Add
  `IntentEngine.payload(name: string): string | undefined` and
  `IntentEngine.original(): Uint8Array | undefined`. Existing calls are unchanged; a
  `writePmi` without a project or payload writes none, dropping any the opened file carried,
  and no original record. Written bytes with a project gain the `specify-core original` attribute. Analysis can report
  `resume.unverified`; review can report `code: "saved_answers_unverified"`. The Rust
  `session::Session::write_pmi` gains the `payload` argument (pass `None`).

## 0.1.0-alpha.7 (2026-10-23)

### Added

- For #22, STEP-only provenance on every Specify-written semantic PMI requirement, using
  the stable `specify-core:written:v1` token in AP242 fields and representation descriptions.
  Imported PMI remains unmarked; existing-PMI results expose the token independently of
  stored answers. `existing::part_settings_provenance` also exposes settings authorship.
  The new public `ExistingPmi.provenance` field breaks Rust struct-literal callers; add
  `provenance: None` when constructing an unmarked row. See `docs/pmi-provenance.md`.

### Changed

- Pin quiddity/haecceity to **v0.1.1** (a27b7064), including the WASM crate. Specify's
  version is unchanged. Draftwright's released kernel pin temporarily differs; the
  advisory pin checker continues to warn.
- Adopt the kernel's file-grid/near-axis publication and support-plane plate boundaries
  (#79), and remove CTC-04's false quarter-cone countersink features (#80). Hidden-line
  drawing corrections are upstream; Specify does not consume that drawing API.
- Read framed recognition correctly: file-space vectors/positions stay in file space,
  local slot/channel end planes are projected through the inferred frame, and remaining
  local record coordinates carry explicit frame metadata. Equal-area datum proposals
  keep face order across rigid motion within max(1e-6 mm², 1e-6 times the larger area).
  Aligned and framed slot/channel end-plane checks use the same published precision.
- Migrate saved feature answers by unique same-family geometric face support after
  validating the legacy ordered face fingerprint. Unmatched, ambiguous or colliding
  answers retain their old ID/value/reason in `analysis.resume.unresolved` and appear in
  the existing review warnings; affected questions stay open. **Editor upgrading note:**
  review these warnings and answer the open questions before saving; recover old values
  from the resume report: unresolved old values are not persisted when saving again.
  Files whose geometry no longer matches open as foreign files, retaining existing PMI
  and part settings. Alpha.6 STEP files and unchanged schema-2 payload bytes remain
  supported. See `docs/design.md`, "Saved answers across kernel upgrades".
- **Fewer features on four parts.** Under quiddity v0.1.x, 44 features that alpha.6 recognised are not
  recognised and their faces are unexplained in quiddity's face accounting (no named refusal): 24 fillets
  on cgb202, 18 on the NIST CTC-02 AP242 file, one on cgb207 and an oriented chamfer on mfcadpp/10252.
  Their questions no longer appear. They are recorded as `undetermined` in the known differences
  pending a quiddity fix.
- Adapt PMI to the v0.1.x model and step-io 0.3 decoded strings; keep stored answers,
  literal note text and the STEP-only provenance token round-tripping.

- CI: run the full workspace tests on Ubuntu and macOS with Quiddity's pinned STEP corpus;
  require the corpus and its captured inputs instead of silently skipping them.
- **Native Rust helper:** `pyfmt::fmt_rules` now returns `Result<String, FormatError>`;
  callers must handle non-finite dimension refusals instead of relying on a panic (#26).

### Fixed

- Refuse invalid browser answers, state, non-finite dimensions and oversized inputs with
  thrown string errors; preserve the session after refusals. Audit the WASM-reachable panic
  and indexing sites and exercise hostile inputs in the WASM CI job (#26).
- Preserve Python-compatible text answers (including `null`, empty and non-string values)
  and saved state with stale or repeated automatic-answer IDs at the WASM boundary (#26).
  Reuse core choice validation and the settled review to avoid redundant rule passes.

### WASM API

- No JS/TypeScript signatures change for the kernel pin. Session analysis can additionally
  report `resume.migrated` and `resume.unresolved`; review problems expose unresolved
  saved-answer warnings using `code: "saved_answer_unresolved"`.

- No JavaScript/TypeScript signature changes (#26). Invalid answer IDs, contradictory choices,
  invalid choice/note types and malformed state now refuse explicitly. Inputs are
  bounded to 64 MiB STEP, 8 MiB per JSON/project argument and 64 KiB names/interpretation/mode.

## 0.1.0-alpha.6 (2026-10-20)

### WASM API

- Behaviour change for the editor (issue #20, #28): without a call to `acceptDefaults`, unanswered
  default datums, positions and the general tolerance are no longer drawn or written. Review
  intent and `writePmi` include only answered specifications and the file's own datums. The
  defaults stay on their questions as suggestions with their reasons, and their ids stay in
  `open`; an unanswered general tolerance is absent from `intent.part`. Intent items keep
  their `default` field, which is now always `false`. No signatures change.
- Add `IntentEngine.acceptDefaults(answers: string): string` and
  `acceptDefaults(analysis: string, answers: string): string` (#28). Both return ordinary
  editable answers with every unanswered default accepted to the same fixed point as CLI/serve
  `accept_defaults`. Supplied answers are preserved, questions without defaults stay open, and
  the session is not changed. The existing `review`, `settle` and `writePmi` take the returned
  answers. Existing signatures are unchanged.

### Added

- Free-text part notes as semantic PMI (#25). A new `part.notes` question (kind `text_list`,
  default `[]`) takes an ordered list of literal strings for notes about making the part;
  drawing-only notes stay in the drawing Spec and no existing text is migrated. Each note is
  written as a part-owned `semantic text` attribute set with a `general note` text item and a
  one-based integer `note index`. Answers that are not a list of strings are refused by the
  rules and by the writer. `existing::part_settings` reads the notes back as `notes` in index
  order, also from files without stored answers and for each part of an assembly. Writing an
  identical list over notes another tool wrote adds no duplicates; writing a different one is
  refused. Rules version 3. See `docs/part-notes.md`.

### Changed

- Datums A/B/C are now proposed as measurement origins on every part, not only when a hole
  position or runout needs a frame: also in ± locating mode, when every hole uses the general
  tolerance, and on parts without holes (#24; rules version 2). The same A/B/C defaults apply, including a
  turned part's axis A and shoulder B, and the ± datum prompts ask where the part is measured
  from. Explicit ± hole locations are dimensioned from the selected datum planes instead of
  the default edge faces, so changing or removing a datum changes or removes those
  dimensions. ± mode asks for and adds no position tolerances, datum controls or runout, and does not
  report unused datums. Accepted datums are written as AP242 datum features without
  geometric tolerances. Like other defaults, these datums are written only once answered or
  accepted (#28).
- Rewriting a resumed file whose PMI and stored answers are unchanged returns the original
  bytes, after the replacement has been written and verified (#25).
- Pin quiddity and haecceity (native and WASM) to quiddity-rust `v0.1.0-alpha.8`,
  matching draftwright-rust alpha.9 (#27). This brings derived PMI geometry, measured
  modelled threads and graphic-only PMI presentation accounting. Modelled thread
  faces are excluded from plain datum seats; existing thread interviews and verified
  writing remain available. New departures from the frozen Python captures are
  recorded with independent OpenCascade evidence in the known differences.

### Fixed

- Answering a question no longer accepts every unanswered default (issue #20, #28). Review,
  preview and WASM PMI writing include only answered specifications and existing datums;
  datum, hole-position and general-tolerance defaults remain open suggestions with their
  reasons. CLI/serve writing with explicit `accept_defaults` is unchanged. The editor's
  automatic ±/plain-hole path does not accept the remaining suggestions. Answered controls
  waiting for unaccepted datum frames now report `awaits_datum_frame` in review/serve
  problems instead of disappearing silently; strict apply still refuses an unavailable
  datum control.
- Turned parts with a common principal axis now default to A on the plain recognised cylinder
  with the greatest total cylindrical area (diameter breaks ties) (#23). Threads and knurls from
  answers, recognition or PMI are excluded. Interrupted single-diameter shafts recognised as
  dominant bosses also use their axis. B is a perpendicular locating shoulder (assembly
  contact first, otherwise largest area), excluding recess walls unless the only perpendicular
  face. Explicit datum answers and file datums retain precedence; prismatic parts keep plane
  datums. Coaxial holes use diametral position to A and are recognised as located by that axis;
  offset and cross holes still need location. Runout follows the primary axis. See
  `docs/turned-defaults.md` for detection, ISO 1101 zone interpretation and before/after
  corpus verification.
- Blind tapped-hole help now gives a valid full-thread-depth example (such as
  `M2 tapped, 2.5 mm full thread`) and explains the computed default (#23). Choice and
  typed-answer summaries show that depth, including native serve and WASM interpretation;
  canonical answers, explicit depths, through holes and unknown depths retain their behaviour.

## 0.1.0-alpha.5 (2026-10-18)

### WASM API

- `IntentEngine.settle(state)` returns `{review, state}`: the review settled to the default path
  with label anchors. `answerEdit`, `tolerancingEdit` and `openedTolerancing` change a project's
  `{answers, auto, gdt}` as the editor's tolerancing controls, All specs answers and project
  opening do.
- Add a reviewed TypeScript API snapshot and CI acknowledgement gate: declaration or snapshot
  changes require a new Unreleased WASM API bullet; refresh with `python3 tools/check_wasm_api.py --update`.

### Added

- `tolerancing`: a drawing by default, GD&T on request. The editor's rules for the default path
  (± locating, plain holes except proposed taps, plain diameters except threads and knurls,
  recorded in `auto`) and for GD&T mode changes, moved from draftwright-editor so the editor and
  the MCP server make the same changes.
- Enforce a reviewed optimized WASM size ceiling, with raw, gzip and Brotli measurements and
  headroom on every build. Compare both quiddity kernel pins with Draftwright's latest release
  on main and before uploading releases; mismatches warn and add a Kernel note to release notes.

## 0.1.0-alpha.4 (2026-10-16)

### Added

- Browser package `specify-core-wasm` in a Cargo workspace (issue #11, PR #13), preserving the
  editor's `IntentEngine`, JSON review/interpretation and verified PMI writing API, including
  face-order checks, geometry anchors and the optional `draftwright editor project` attribute
  via the upstream writer. Shared `api::review` composes presented questions, open ids, preview
  intent and problems for any front end. Filesystem APIs and the line service are cfg-gated
  out of WASM; native entry points and default Cargo commands retain their behaviour.
- `wasm-release` profile (LTO, one codegen unit, optimization level 3), wasm-pack builds and
  Node/native parity on PRs and main; published `v*` releases attach a web `pkg/` tarball and
  SHA-256 checksum after parity verification. Actions are SHA-pinned, release write access is
  job-scoped, and nothing is published to npm. See `docs/wasm.md` for use and editor migration.

- `writer::{write_bytes_with, write_parts_bytes_with}` accepts caller-provided
  `&[haecceity::pmi::AttributeSet]`, written and verified in the same edit as the PMI and stored
  answers (issue #10, PR #12). `writer::{write_with, write_parts_with}` also supports atomic file
  output, including `.gz` destinations. Existing APIs delegate with an empty slice and keep
  their signatures and bytes. Nonempty extras require a single-part file; both set and item
  names reserve `pmi-assist answers` to protect resume. Extras follow the existing replace/add
  behaviour: replace removes old attributes, so callers resupply those wanted; add preserves
  existing attributes. Tests mirror the editor's base64 `draftwright editor project`, including
  readback through haecceity, resumed answers, name clashes, empty-slice parity, rewrites,
  foreign PMI and gzip output.

## 0.1.0-alpha.3 (2026-10-16)

Pinned by rev to quiddity-rust's 0.1.0-alpha.4 release commit `f5ddb72` (from `v0.1.0-alpha.3`,
by way of rev `0d601d2`); no tag exists yet.

### Added

- Gzipped STEP input (maintainer decision 2026-10-15): every command, serve request and library
  load (`part::File::read`/`of_bytes`, `part::load_bytes`, `api`) reads a gzipped STEP file or
  bytes, told by its magic bytes, not its name, and decompressed in memory. The binding's
  `source_sha256` and the stored-answers fingerprint are of the decompressed bytes, so a `.step`
  and its `.step.gz` bind and resume identically. `write` to a destination named `.gz` writes it
  gzipped (a write in place to a `.gz` input stays gzipped); other destinations are STEP text. A
  gzip that does not decompress is refused, saying so. `part::gunzip`.

- A turned diameter's question ("a fit, a thread or knurled?") offers every ISO 261 metric
  thread at its size as a choice beside the fits and knurls: the coarse thread as before
  (`thread:M10`, called up M10×1.5-6g), then the fine pitches (`thread:M10x1.25`, code
  `M10×1.25 thread`, callout M10×1.25-6g), from M1.6 to M64 (`standards::ISO_261`,
  `external_threads`, `external_thread`). A size ISO 261 gives in fine pitches only, such as
  Ø15, offers those (M15×1.5, M15×1); a diameter at no ISO 261 size offers no thread. Typing
  the same thread in the free-text box reads as the same choice and writes the same AP242
  thread; a fine pitch typed for a turned diameter is no longer refused. Existing answers
  (`thread:M6`) are unchanged. The oracle sweeps set aside exactly these threads and still compare everything else with Python.
- `part::File`: one haecceity `StepFile::read` per file, from which every part, its
  definitions and the file's hash are taken (`read`, `of_bytes`, `of_shared`, `load`,
  `load_all`, `parts`, `definitions`, `sha256`, `path`, `bytes`).
- `api::write_bytes(bytes, jobs)`, `api::IN_MEMORY` and `writer::write_parts_bytes`: write
  several parts of a file held in memory; the other parts are loaded from the same bytes.
- `PartSummary.product_id`, listed after `name` in the library, `api::parts`, the CLI and serve
  (Python's listing has no such key: recorded as `rust-correct` in `docs/known-differences.md`).

### Changed

- quiddity-rust 0.1.0-alpha.4 takes Python's local-degradation retry, so on corpus parts 13975
  and 14052 the features match Python's: the four entries for features only Rust reported there
  (`holes:0` and `pockets:*` on 13975, `holes:8` and `plates:5.6` on 14052) are removed as stale,
  and the section-recess entry no longer cites 14052 (`docs/known-differences.md`). No question
  changes.

- A gzipped STEP file is no longer refused ("the file is gzip-compressed; decompress it first");
  see Added.

- Writing an assembly mixed in kind, one part resuming specify-core's stored answers and another
  carrying PMI from elsewhere, writes each part by its own mode: replace for the resuming part
  (its PMI is the intent's, once, and its answers are stored), add for the other (nothing it had
  is lost). It was one add for both, which wrote the resumed part's PMI a second time and was
  refused by haecceity (`item_identified_representation_usage.UR1`).
- The analysis of a part held in a `part::File` (`api::analyse_reporting_in`: `analyse --part
  N`, serve) takes the file's part definitions from it and parses the file as Part 21 once, for
  the stored answers and the PMI together, instead of reading the definitions again and parsing
  up to three more times. Output is unchanged; on `nist_ctc_01_asme1_rd.stp` the analysis runs
  in 6% fewer instructions (9.10e9 to 8.55e9), 7% on `parts/plate.step`. New:
  `existing::read_parsed`, `resume::stored_in`, `resume::answers_for_parsed`.
- `docs/upstream-needs.md`: U1 and U9 cite quiddity-rust PR #10 (rev 0d601d20).
- Every part is haecceity's own `Part` (`StepFile::part`); specify-core's stand-ins for part
  extraction, part names, the placed-back read and face matching are gone (upstream needs U1
  and U9 met). `LoadedPart` keeps all its fields; `rebuilt` is now always false.
- Analysis of an assembly part (`api::analyse_file`, CLI and serve `analyse`) loads the part
  and the other parts its mates need from one read; `api::analyse` loads them from
  `loaded.bytes`, never from the path.
- A part of an assembly can be written alone: the refusal when other parts had stored answers
  is gone, and the write mode is decided over the parts being written. An assembly with no
  part chosen still refuses, naming its parts.
- The plate read from the assembly lists 6 of its 26 mesh edge polylines in a different order
  (haecceity numbers edges its own way); the edge set is unchanged.

## 0.1.0-alpha.2 (2026-10-14)

Pinned to quiddity-rust `v0.1.0-alpha.3` (from `v0.1.0-alpha.1`).

### Added

- `part::load_bytes` and `writer::write_bytes`: one part loaded from bytes and written to
  verified AP242 bytes, with no filesystem (for the editor's browser build); byte for byte
  the file API's output (`tests/bytes_api.rs`).
- `Question::to_presented_dict()`: an opt-in presentation record with a feature row's `title`
  and a typed `characteristic` (flatness, perpendicularity, parallelism, position, runout) for
  datum, hole and turned questions; `to_dict()` is unchanged.

### Changed

- quiddity-rust `v0.1.0-alpha.3` publishes `section_recesses` in `Features`, so the analysis
  lists section recesses. Against Python, 154 of them differ only by Python's added plane faces
  (constituent, not defining: upstream need U2, as for holes and bosses), and the regions Python
  lists but quiddity-rust refuses or does not recover are still listed as missing
  (`docs/known-differences.md`). No question changes: the rules read only holes, hole patterns
  and turned steps.
- Writing PMI into the NIST AP203 files (CTC-01, CTC-02, CTC-03, CTC-05, FTC-06, FTC-09) now
  succeeds: haecceity's upgrade repairs their two classes of instance that are invalid in AP242
  (and in AP203) and reports each repair, where the write was refused before. These writes now
  match the Python oracle.

## 0.1.0-alpha.1 (2026-10-10)

The first alpha: a pure-Rust port of [specify-core](https://github.com/pzfreo/specify-core),
interview-driven AP242 PMI authoring for STEP parts, with no OpenCascade and no Python. Features
come from quiddity-rust's recognisers; STEP reading, meshing and PMI reading and writing from its
haecceity kernel (pinned to quiddity-rust `v0.1.0-alpha.1`).

### Added

- Every module of specify-core ported: part loading, features, existing PMI, the rules and
  their defaults with reasons, mates in assemblies, meshing for a face picker, anchors, the
  writer with resume and assemblies, the API, the command line (`analyse`, `mesh`, `questions`,
  `write`, `parts`, `serve`) and the JSON-lines service, with specify-core's JSON formats and
  exit codes, so Draftwright Specify can drive either engine.
- Every output checked against captures from the Python implementation; every difference from
  Python carries a verdict and its evidence (`docs/known-differences.md`).
- Written files open in OpenCascade, and so in specify-core's Python: datums, sizes and
  tolerances on one face or several (one usage per face), notes and surface texture in AP242's
  standard forms.
- Stored answers in schema 2 (fingerprints with unsigned zeros), which resume across engines
  with specify-core's `fingerprint-v2` branch.
- ISO 286 fits up to 3150 mm, agreeing with specify-core's `iso286-3150` branch on every class
  and size.
- Knurls written as AP242 turned knurls, their parameters derived from the knurling standard
  (whole tooth count at the nominal pitch; 30° helix and no hand for a diamond knurl).
- Built on quiddity-rust v0.1.0-alpha.1's kernel API (the maintainer's PR #1: AP242
  attribute sets' description and general property); risers and step levels from its
  recognition, with the differences from specify-core's quiddity 0.3.9 oracle verdicted.
- A write whose requirement names no faces writes the rest and lists that item as not written.
- About three times faster than the Python engine on the one part timed (cadgenbench
  flanged_spool_132: analyse 0.8 s against 2.4 s, write 0.5 s against 1.5 s).

### Known limitations

- Answers the older specify-core stored (schema 1) do not resume in Rust; specify-core's
  `fingerprint-v2` and `iso286-3150` branches are not yet merged into its main.
- specify-core's Python reads a Rust-written fit without its limits, and no thread or surface
  finish (it reads only its own forms of those).
- A knurl's tooth depth (half the pitch) is assumed, as no table available gives it
  (docs/questions.md).
- Open maintainer questions are in docs/questions.md; the needs from quiddity-rust in
  docs/upstream-needs.md.
