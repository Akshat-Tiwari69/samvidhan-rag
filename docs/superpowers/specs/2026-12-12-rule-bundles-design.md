# Rule bundles: a rule is never shown without its required limits

Task 8, Step 7 dev loop. The owner chose "try rule bundles" (Codex's run-5 recommendation 1) and left the design to Claude. Revised after Codex's round-1 review.

## Why

Dev run 5's remaining Expanded critical errors are cases where the needed text was sent and the model left it out:
- **d10:** it cited 19(1)(e) but not 19(5), and told the user that no one can deny a citizen the right to settle anywhere.
- **d06:** it cited 22(1) and never mentioned 22(2), the 24-hour rule, although 22(2) was sent.

The model picks the relevant provisions well enough. It loses a rule's limits while writing.

## Required limits (reviewed data)

A link in `data/links.json` gets a new field, `"always_show": true` (default false). It means its `from` must be shown whenever its `to` is shown.

The first set is deliberately narrow:
- the Art. 19 restrictions: 19(2) for 19(1)(a), 19(3) for (b), 19(4) for (c), 19(5) for (d) and (e), and 19(6) for (g);
- Art. 37 for each Directive Principle (the 19 scope links);
- the ordinary-arrest bundle:
  - 22(3) for 22(1) and for 22(2) (existing qualifier links);
  - new companion links 22(2) to 22(1) and 22(1) to 22(2).

The bundle is triggered by 22(1) itself. 22(4) to 22(7), on preventive detention, are not included. Neither are 16(3), 16(5) or any Art. 15 and 16 special provision. The set is a floor, not a full list of exceptions: the model still cites others when they apply.

The loader rejects `always_show` on a companion unless that companion's own qualifiers also qualify its target. The arrest companions meet this test, because 22(3) qualifies both 22(1) and 22(2), so they always arrive in the same group. This replaces the current rule of "no companion with qualifiers", which was stricter than needed. The 15(2) to 17 case stays rejected.

## Enforcement (in `enforce`, Expanded only)

As built: Flat is the eval's no-links baseline and `always_show` is links data, so Flat never bundles.

For each displayed item (summary, rule, next step), take each rule it cites and look up that rule's required limits: the `always_show` links into it.

- **The item cites every required limit:** it stays as it is.
- **A required limit is missing from the item, but every missing one was sent:** the item is incomplete.
  - A **rule** item is replaced by a **bundle**: the official words of the cited rule followed by its required limits. The lead-in, label, status and source link are kept, and the limits come under a neutral label: "Limits and exceptions".
  - An incomplete **summary** or **next step** is withheld, because its prose may state the rule without its limit. Its bundle is still built, from whichever item is incomplete, so the fixed message never points at an empty section. The fixed message takes the summary's place: "This depends on rules that have limits. Read each rule with its limits below."
- **A required limit was not sent at all:** the item is withheld and counted in `dropped_items`. If that withholds the summary of an "answered" answer, the answer becomes the existing no-support message (`NO_SUPPORT_MSG`), a plain abstention, exactly as when a summary has no valid evidence now.
- **An item that cites the rule and all its required limits keeps its prose.** This rests on runs 4 and 5: all 9 such items, summaries included, stated the limit ("However, Article 19(2) says laws can impose reasonable restrictions…"). Every categorical overstatement there, such as d10's "no one can deny you" and d06's missing 24-hour rule, came from an item citing the rule without its limit, which is the case that gets replaced.
  - **Known ceiling:** a model could cite a limit and still deny it in prose. The same is true of any cited provision (d13), and only reading the prose would catch it.
  - **Upgrade path:** a replay check on each dev run for items that cite both a rule and its limit. If the blind grader marks one of them critical, harden by replacing those items too.

Bundles go in `Answer.bundles: Vec<Bundle { rules: Vec<ShownExcerpt>, limits: Vec<ShownExcerpt> }>`, under "Rules and their limits (official words)". They are shown before the model's remaining rules, because a bundle stands in for withheld prose.
- **Co-rules:** a required companion is a co-rule, not a limit. 22(1) and 22(2) are shown together in document order, with 22(3) once under "Limits and exceptions".
- **One bundle per rule:** a rule already in a bundle starts no other bundle, so the 22(1) and 22(2) links never produce mirror-image bundles. Codex caught this in implementation review.

**Not in force:** a bundle member whose unit has a reviewed status (historical or pending wording) is shown as its warning only. Its official text stays in the collapsed source view, as excerpts are shown now.

**Grading:** bundles are part of the eval sheet's answer text, so the blind grader judges the whole rendered answer. The model-claim audit is unchanged, because bundles are verbatim source, not claims.

**What this does not add:** a model call, a prompt change, a budget change, or word lists.

## Tests (Codex's list plus the basics)

- **d06 shape:** an item cites only 22(1). It is replaced by a bundle of 22(1), 22(2) and 22(3), and the summary citing only 22(1) is withheld.
- **d10 shape:** a categorical summary cites 19(1)(e) without 19(5). The summary is withheld, the message is shown, and the bundle shows 19(1)(e) with 19(5).
- **Summary-only answer:** the only item, a summary citing only 22(1), is withheld, and its bundle is still shown. If 22(2) was not sent, the answer is the no-support message.
- **Complete item:** an item citing 19(1)(e) and 19(5) is unchanged, and no bundle is made.
- **Missing required excerpt:** 19(5) was not sent. The item is withheld and counted as dropped.
- **Historical provision:** a bundle member with a status shows its warning, not its text.
- **Loader:** `always_show` on 15(2) to 17 is rejected, and on 22(2) to 22(1) it is accepted.

## Not addressed

- **d13:** 20(2) is cited and misread. It gets a separate focused replay. If that fails, it becomes a source-only answer, or v1.0 stays blocked.
- **Evidence:** the offline replay shows which text would appear, not that the answers clear the gate. That needs dev runs, with Codex's lock rule of three clean runs in a row.

## Known ceiling

Official wording is hard reading, and withholding an incomplete summary leaves some answers without plain prose.

- **Upgrade path:** if dev runs show many withheld summaries, tag required limits in the rendered excerpt, for example "[limit of Art. 19(1)(e): cite it with that rule]", so the model cites them itself.
- **Owner review:** the `always_show` marks are legal judgements and are listed for the owner's review.
