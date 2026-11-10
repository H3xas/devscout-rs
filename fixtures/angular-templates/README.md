# angular-templates

A small Angular application whose components read their members from external
and inline templates. `map` turns each member into a name row and each template
read into a `uses-member` edge, and `refs` lists the template lines. The names
are invented. Nothing here is meant to build.

## Components

| File | Class | Template |
| --- | --- | --- |
| `src/app/profile-card.component.ts` | `ProfileCard` | `./profile-card.component.html` |
| `src/app/motto-banner.component.ts` | `MottoBanner` | `motto-banner.component.html`, a bare path |
| `src/app/widgets/badge-widget.component.ts` | `BadgeWidget` | `../shared/badge-view.html` |
| `src/app/inline-notes.component.ts` | `SingleNote`, `DoubleNote`, `BacktickNote` | inline, one for each quote form |
| `src/app/search-list.component.ts` | `SearchList` | `./search-list.component.html` |
| `src/app/panels/*.component.ts` | `AlphaPanel`, `BetaPanel`, `GammaPanel` | one template each |
| `src/app/gap-showcase.component.ts` | `GapShowcase` | `./gap-showcase.component.html` |
| `src/app/template-sources.component.ts` | `MissingTemplate`, `ComputedTemplate`, `SubstitutedTemplate` | a missing file, a constant, a substitution |
| `src/app/member-kinds.component.ts` | `MemberKinds` | inline |
| `src/app/entity-forms.component.ts` | `EntityForms` | `./entity-forms.component.html` |
| `src/app/entity-forms.component.ts` | `EntitySingle`, `EntityDouble`, `EntityBacktick` | inline, one for each quote form |
| `src/app/entity-forms.component.ts` | `EntityConjunction` | inline, conjunctions with no space after the operator |
| `src/app/trailing-list.component.ts` | `TrailingList` | `./trailing-list.component.html` |
| `src/app/trailing-list.component.ts` | `TrailingInline` | inline, an array literal with a trailing comma |
| `src/app/numeric-forms.component.ts` | `NumericForms` | `./numeric-forms.component.html` |
| `src/app/numeric-forms.component.ts` | `NumericInline` | inline, the same number forms |
| `src/app/valueless-keys.component.ts` | `ValuelessKeys`, `ValuelessInline` | `./valueless-keys.component.html`, and the same lines inline |
| `src/app/keyed-panel.component.ts` | `Panel`, `InlinePanel` | `./keyed-panel.component.html`, and inline for the second |

`src/app/plain-helper.ts` declares `PlainHelper`, a class without a decorator, so
its member gets no name row. `src/app/showcase-base.ts` declares the base class of
`GapShowcase`.

## Template forms

`profile-card.component.html` reads one member on each line, except its last
line, which reads two. The structural lines are `*ngIf`, `*ngFor` and one more
directive. The `*ngFor` puts its `of` expression and its `trackBy` on two lines.
The binding lines are `[property]`, `[attr.x]`, `[class.x]`, `[style.x]`,
`(event)` and `[(twoWay)]`. Then come interpolation in text and in an attribute
value, a member chain, `this.`, a pipe with an argument, and a call with an
argument. The class also declares
`unusedFlag`, which no template reads.

`search-list.component.html` declares a `#ref`, a `let-x` on `ng-template`, an
`*ngFor` item with `index as`, an `*ngIf` with `as`, and `$event`. Each local has
the name of a field of the class. References are scoped to their containing view;
a plain template creates a child view for its body. Only the last line reads the field `item`
outside the local's scope.

The three panels declare a field with the same name. The first two templates
read it, and the third template reads another field.

`entity-forms.component.html` writes its bindings with HTML character
references: named references, decimal numerics, a reference inside a quoted
literal, and an encoded newline. Its lines 8 and 9 split one binding across a
literal newline, and its line 5 declares a structural local with a member's
name. Lines 10 to 13 hold conjunctions. One writes a raw `&&` with no space.
One encodes the second ampersand. One puts a space before the operator. The
last is a raw pair that matches the encoded pair on line 1. The inline
components hold the same forms in a single-, double- and backtick-quoted
template. One more holds conjunctions written without a space.

`trailing-list.component.html` holds one array literal with a trailing comma
before `]`. Its inline companion holds the same array. Both hold the same title
and suffix elements.

`numeric-forms.component.html` writes one number form on each line. It holds the
forms Angular reads (`1.2.3`, `1e5e3`, `5.`, `.5`, `1_000`, `1e-3`, `1E+3`). It
also holds the forms Angular refuses (`1__0`, `1_`, `1_.5`, `1._5`, `1e`, `1e+`,
`1ex`). One line has a number before an identifier in a binding, and one has it
in an action. One line has a microsyntax key after a number. Four lines hold
object keys. Its inline companion holds the same lines.

`keyed-panel.component.html` reads a member through `this` with a quoted key on
each of its first two lines. Its third line names no member, and its last two
lines use `this` in a form the scanner refuses. Its inline companion holds the
same five lines.

## Sites without an edge

`gap-showcase.component.html` opens a conditional block. Its condition and body
both bind normally under the Angular 18.2.10 baseline. The template also holds a binding whose encoded
conjunction now decodes, and it reads a member of the base class, which gives an
`unknown-member` row.
`template-sources.component.ts` names a template that does not exist, takes its
`templateUrl` from a constant, and builds its `template` with a substitution.
`member-kinds.component.ts` reads a static member.

`orphan-view.html` holds reads, an expression that the scanner cannot parse and
a control flow block, but no component names it, so it gives nothing.

`valueless-keys.component.html` and its inline companion cover structural keys
without a value at end of input or before `let`/`as`, with and without a colon.
Lines 1–6 keep valued reads and declare locals; lines 7–10 split a number from
a valueless key (`123title`, `0xFF`, `10n`, `1.foo`). Lines 11–13 retain a valued
numeric/key clause, a first expression and a valued input. Line 14 reads the
same-named members outside the local scopes. Lines 15–20 refuse missing aliases
or locals, an unfinished value and keys before separators. Lines 21–28 retain
the property-binding and event-action refusals for the number/key forms.
The components declare members named after keys, declaration tokens, locals
and aliases so an unintended read becomes visible as an edge.

## Quoted entity contexts

Angular 18.2.x is the baseline, with @angular/compiler 18.2.14 as the exact evidence pin.
`quoted-literals.component.ts` and its external HTML cover the five callers, URL ampersands,
unknown-name refusal isolation, exact keyed members and single/double/backtick inline templates.
Attributes decode terminated ASCII-letter names, refuse unknown names, and preserve names with
no terminator or with digits. Interpolation decodes recognized names including digits and
preserves unknown replacement spans without retrying nested ampersands. Unterminated `&#38`
refuses in attributes and stays text in interpolation. Named values can contain multiple scalars.

`quoted-entity-contexts.json` is the reusable, offline corpus, schema version 1:

- `schemaVersion`, `angularVersion`: schema and exact compiler version, never relabelled.
- `source`: package, published tarball URL, tarball SHA256 and compiler SHA256.
- `cases`: exactly 40 cells (eight spellings crossed with five contexts), each with a unique,
  stable public `id` and `context` (property, event, text_interpolation,
  attribute_interpolation or microsyntax).
- `input`: exact `literalSource`, `expression`, complete `template` and physical `firstLine`.
- `angular`: observed `status` (accepted/error), exact `literals` and compiler `errors`.
  Error text is provenance, not a devscout diagnostic contract.
- `devscout`: `status` (accepted/refused), ordered `reads` (`name`, `line`), `gaps`
  (`line`, `reason`) and `literalTokens` (`content`, `line`). A null content is the escaped-key
  sentinel. Refused cells have no reads/tokens and one unparsed-expression gap.

The fixture retains the published compiler's 34 accepted and six error outcomes. Rust tests
validate the full Cartesian product, production scanner callers and exact literal token values.
Run offline with `cargo test angular_literal_entities_ac_`. No Angular install or network is used.
A later compiler oracle must verify patch-pin agreement or report a mismatch with 18.2.14,
keeping the original provenance and observations.

The complete named data and MIT notice ship in `src/ngtemplate/entity_names/`. Regenerate using
`node tools/generate-angular-entity-data.mjs compiler.mjs`, or add `--check` for byte comparison.
Supply the published 18.2.14 `fesm2022/compiler.mjs` explicitly; the tool verifies its SHA256
before extraction and never downloads or executes package scripts. Changing the pin requires new
compiler evidence and an explicit corpus version/provenance decision. The canonical sorted table
SHA256 is `46e5c519dfb0b7ec46784bcfeb503522a1494cd5b80d40b1f35fb8f8f351d4fe`.
