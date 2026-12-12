"""Bank fetchers for Pennywise 2.0.

Fetchers read secrets on stdin and print JSONL on stdout (see docs/PROTOCOL.md).
They never open a database and never make transaction ids.
"""
