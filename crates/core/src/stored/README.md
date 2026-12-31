# The stored samples (`.bin`)

A `.bin` file in a folder `stored` is a sample of what households store or sign: the very bytes, as the code wrote them. They are no programs, nothing of a real household is in them, and the app does not contain them. Only the tests read them.

They show that a new version still reads what an older one wrote. A server keeps sealed names and signed changes for years and cannot translate them, as it cannot read them. A change of the code that no longer reads these samples would lose the data of every household.

| Sample | Holds |
|---|---|
| `crypto/stored/locked.bin` | Content locked to a public key |
| `crypto/stored/signature.bin` | A signature |
| `keys/stored/locked.bin` | A household key, locked for a member |
| `record/stored/household.bin` | The sealed record of a household: its name, time zone and first day of the week |
| `record/stored/member.bin` | The sealed record of a member: name and absence |
| `roster/stored/list.bin` | A signed list of members with every kind of change |

Shorter samples are written as text in the tests themselves.

## How they are checked

The test `stored_forms_still_open` beside each sample does two things:

1. It opens the sample and compares what is inside.
2. It makes the same thing again, from fixed secrets and with `NotRandom`, which gives the same bytes at every run and exists in tests only. The result must be the sample, byte for byte. So nobody has to trust a file that they cannot read.

## If that test fails

The code writes or reads another form than before.

- **After the first release, no sample ever changes.** Servers and devices hold data in that form. Give the new form the next format number, keep reading the old one, and add a sample beside the old one.
- **Before the first release,** a form may change in place. Then make its sample again, and say so in the pull request.

## How to make a sample

1. In the tests of the module, write a function that makes the value from fixed secrets and `NotRandom`, as `to_store` in `record/tests.rs` does.
2. For one run, let a test write the bytes, such as `std::fs::write("src/record/stored/household.bin", &record.sealed)`. The path starts at `crates/core`. Remove that line again.
3. Extend `stored_forms_still_open` with both steps from above, and the table on this page.
4. `git status` must show no other sample as changed.
