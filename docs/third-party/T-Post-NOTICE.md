# T-Post attribution

Ghostbook's public Facebook Page Plugin reader is adapted from the strategy
and parsing logic in [T-Post](https://github.com/toddsmith456/T-Post), commit
`807342b4f73649ef24532bc4c748e047ea3003aa`, in particular
`FacebookProfileFetcher.kt` and `FacebookHtmlParser.kt`. T-Post is MIT licensed;
its copyright and license are reproduced in `T-Post-LICENSE` in this directory.
Unlike T-Post's scheduled bridge, Ghostbook fetches only when Refresh is pressed.
