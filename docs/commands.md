# Editing commands

The app and CLI share `scrupulous_studio_engine::Command`. JSON uses a `command` discriminator in snake_case, with PascalCase element/paper enum values. Colors are `[red, green, blue]`. IDs are document-local positive integers; inspect a script to find scene IDs, or use `layout` for element IDs.

```json
{"command":"set_text","id":4,"text":"A new opening image."}
{"command":"set_kind","id":4,"kind":"Action"}
{"command":"set_style","id":4,"style":{"bold":true,"italic":false,"underline":false}}
{"command":"insert","after":4,"kind":"Character","text":"BRANCH"}
{"command":"split","id":4,"offset":6}
{"command":"scene_meta","id":3,"synopsis":"The signal returns.","color":[80,150,160],"omitted":false}
{"command":"number_scenes","locked":true}
{"command":"move_scene","id":3,"before":null}
{"command":"add_note","paragraph":4,"text":"Make the image more specific."}
{"command":"add_revision","name":"Blue","color":[70,130,210],"date":"2026-10-13"}
{"command":"replace_all","query":"raccoon","replacement":"raccoon carcass","match_case":false}
{"command":"add_tag","paragraph":3,"category":"Props","item":"raccoon"}
{"command":"set_schedule","rows":[{"type":"Scene","scene":3,"day":1,"minutes":30},{"type":"Break","label":"Lunch","day":1,"minutes":45}]}
{"command":"save_version","name":"Production draft"}
```

Run each object on its own line with `scrupulous-studio-cli run INPUT OUTPUT commands.jsonl`. Use `-` to read the batch from stdin. The output is written only after every command succeeds. A failed command reports its line number and leaves existing output files untouched.

| Command | Parameters |
|---|---|
| `set_text` | `id`, `text` |
| `set_scene_mapping` | scene heading `scene` ID, `mapping` object (`intention`, `obstacle`, `reaction`, optional `three_act` with `act_one`, `act_two`, `act_three`, and optional `position: [x,y]`); empty defaults remove stored mapping |
| `arrange_scene_mappings` | none; clears manual card positions, preserves mapping notes |
| `paste_fountain` | `id`, `start`, `end` (Unicode scalar offsets), `replace_all` (replace the screenplay body), `source` (Fountain text); one undo step |
| `paste_prose` | Same fields as `paste_fountain`; Action paragraphs inherit the receiving Action, Dialogue, or General element |
| `set_kind` | `id`, `kind` |
| `set_style` | `id`, `style` (`bold`, `italic`, `underline`) |
| `split` | `id`, `offset` in Unicode scalar values |
| `insert` | `after` ID or null (start), `kind`, `text` |
| `delete`, `merge_previous` | `id` |
| `move_scene` | scene `id`, `before` scene ID or null (end) |
| `scene_meta` | `id`, `synopsis`, `color`, `omitted` |
| `number_scenes` | `locked` |
| `show_scene_numbers` | `show` |
| `dual_dialogue` | second character cue `id`, `enabled` |
| `set_title` | `title` object (title/credit/author/source/draft_date/contact), `include` |
| `set_paper` | `paper`: `Letter`, `A4`, `Legal`, `A5`, or `B5` |
| `set_goal` | `words` |
| `add_note` | `paragraph`, `text` |
| `update_note` | `id`, `text`, `resolved` |
| `delete_note`, `delete_beat` | `id` |
| `add_beat` | `title`, `body`, `color`, `x`, `y` |
| `update_beat` | complete `beat` object (id/title/body/color/x/y/scene) |
| `add_revision` | `name`, `color`, `date` |
| `set_revision` | revision `id` or null (off) |
| `clear_revisions` | none |
| `replace_all` | `query`, `replacement`, `match_case` |
| `rename_character` | `old_name`, `prose_name` (alternate spelling; empty string for none), `new_name`, `mentions` (approved `{paragraph,start,end,text}` matches, scalar offsets) |
| `set_character_gender` | character cue `name`, `gender`: `Men`, `Women` or `Unspecified`; creates a manual override |
| `reset_character_gender` | character cue `name`; removes its override and restores role-word detection |
| `set_production` | scene `scene`, `properties` object (story_day/time_of_day/story_date/studio/running_seconds/extras/notes/budget/act); omitted fields default |
| `add_tag` | `paragraph`, nonempty `category`, nonempty `item` |
| `delete_tag` | tag `id` |
| `set_schedule` | `rows` array; `type`: `Scene` with scene/day/minutes, or `Break` with label/day/minutes |
| `save_version` | nonempty `name`; saves the document without nested version history |
| `restore_version` | version `id`; replaces content, retains version list, undoable |

`rename_character` always changes exact character cues, preserving extensions. Only the supplied `mentions` are changed elsewhere in printed script paragraphs; use `[]` for cues only. Obtain candidates with `scrupulous_studio_engine::rename::preview`. Match offsets are Unicode scalar positions and `text` must equal the original matched name. Stale or duplicate approvals reject the whole command. Searches use literal Unicode case-insensitive names and word boundaries; replacements keep uppercase/lowercase or the spelling of `new_name`. Explicit SmartType character entries update and deduplicate when names combine. The operation uses one undo step and the usual revision tracking.

Find/replace compares lowercase scalar windows when case matching is off; this is not a language-specific full Unicode case-folding engine. Offsets are neither UTF-8 bytes nor grapheme cluster counts. Every command validates the resulting document before commit.

Scene properties and schedule rows require valid heading IDs. Running time is capped at 86,400 seconds, schedule durations at 1,440 minutes and day numbers at 100,000. A document can hold at most 20 named versions, subject to the overall file-size limit.

`project-sample` creates a native multi-document `.scrupulous-project` workspace. `project-inspect` prints its library; the `workspace-sample` and `workspace-inspect` aliases do the same. `schedule` and `breakdown` export current-document production CSV with quoted fields and escaped quotes. Command batches currently operate on individual script files rather than workspace libraries.

## Production commands

All changes use the same validated, undoable engine as the menus. Offsets are Unicode scalar positions in the paragraph.

| Command | Fields |
|---|---|
| `standard_revisions` | Initializes standard sets only when none exist |
| `set_revision_mode` | `enabled`; retains the selected set and existing marks |
| `select_revision` | set `id`; leaves recording unchanged |
| `set_revision_settings` | `settings`: enabled, display (`Active`, `All`, `Collated`, `SinceFullDraft`, `None`), show_page_colors, mark_location, pdf_page_colors, revised_pages_only |
| `update_revision` | `revision` object: id, name, date, color (paper), text_color (optional), style, mark, full_draft, native_id (optional) |
| `delete_revision` | `id`; select another set first |
| `reorder_revisions` | complete ordered `ids` |
| `mark_revision` | paragraph `id`, `start`, `end`, `clear` |
| `set_scene_number_settings` | `settings`: scheme (`Suffix`/`Prefix`), show_left/right, left/right (inches), start, keep_existing, from_current, restart_each_act |
| `set_scene_numbers_locked` | `locked`; unlocking preserves numbers |
| `renumber_scenes` | `remove`, `from` (heading id or null); respects keep_existing |
| `edit_scene_number` | heading `id`, `number` (string or null) |
| `lock_pages`, `lock_inserted_pages`, `unlock_inserted_pages`, `unlock_all_pages` | No fields |
| `relock_pages` | `paragraph`; renumbers/relocks from that paragraph onward |
| `adjust_locked_page` | `label`, `paragraph`, `offset` |
| `edit_locked_page_number` | existing `label`, new `number` |
| `lock_new_page` | `paragraph`, `offset`, unique `label` |
| `unlock_page` | `label` |

The older `number_scenes` command retains its renumber-and-lock behavior for existing command batches. Use the dedicated lock switch when preserving issued numbers. `add_revision` retains its previous behavior of activating the new set and recording edits.
