### Fixes

- A vetted list at the accepted serial is now refused when its bytes differ from the accepted list: one serial signed over two lists is the double signing the floor of 4.1 refuses, and the refusal `SerialEqualBytesDiffer` names the equal serial and both digests (#4792).
