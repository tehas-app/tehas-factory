### Changes

- A vetted list at the accepted serial is now refused when its bytes differ from the accepted list: one serial signed over two lists is the double signing the floor of 4.1 refuses, and the refusal `SerialEqualBytesDiffer` names the equal serial and both digests (#4792).
- The auto-approval gate holds the same rule as the accept gate: a candidate at the accepted serial whose bytes differ from the accepted list is refused there too, with the same `SerialEqualBytesDiffer` refusal naming the serial and both digests, so one serial never auto-approves a pin from bytes the accept rule would discard (#4792).
