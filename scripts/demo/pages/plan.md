# CSV export

Shops ask for their orders as a file they can open in a spreadsheet. A button on the orders page writes one.

```flow
Orders page -> Export -> CSV file -> Shop
```

## Large exports

An export of 50,000 orders takes 40 seconds. A page cannot wait that long.

```decision
{ "id": "large-exports",
  "question": "What happens above 50,000 orders?",
  "options": [
    { "key": "A", "label": "Refuse with a message", "then": "Nothing to build; large shops ask support." },
    { "key": "B", "label": "Write the file in the background", "then": "One more job; the file is kept for a day." } ],
  "recommend": "B",
  "reason": "The large shops asked for the export first." }
```

## Old files

A few shops still use the old spreadsheet export.

```decision
{ "id": "old-export",
  "question": "What happens to the old export?",
  "options": [
    { "key": "A", "label": "Keep it until March", "then": "Shops have time to change." },
    { "key": "B", "label": "Remove it now", "then": "Less code, and some shops call." } ],
  "recommend": "A",
  "reason": "Eleven shops used it last month." }
```

## Out of scope

Exports on a schedule stay for later.
