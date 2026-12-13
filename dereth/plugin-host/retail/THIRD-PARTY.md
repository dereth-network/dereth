# Third-party work in the retail plugin host

The retail plugin host is under the MIT licence, as the rest of Dereth's client is. One of its client fixes follows a
finding someone else published.

## The palette leak (eriknihlen)

The client fix `palette-leak` mends a leak of the retail client's: each modified palette (the colors of creatures,
armor and items) takes one reference too many when it is made, so it is never let go. eriknihlen found the leak and
published a patcher for it at https://github.com/eriknihlen/ac-eor-palette-leak-fix (commit
`8fae71cceb810cbdd3c9dd823e39f8778b92d61f`), under the MIT licence below. The host's fix is written anew: it carries
none of the patcher's code, and changes one byte at each of the two places, where the patcher writes three. The
credit is for the finding.

```text
MIT License

Copyright (c) 2026

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

This license applies only to the patcher script and accompanying documentation
in this repository. The patched binary it produces is a derivative of the
Turbine/Standing Stone Games acclient.exe and inherits its copyright; this
repository does not redistribute the binary.
```
