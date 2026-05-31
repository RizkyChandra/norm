#!/usr/bin/env bash
echo "=== memscan Test App ==="
echo ""
echo "Run this in terminal 1. Then in terminal 2:"
echo "  cd $(pwd) && sudo cargo run"
echo ""
echo "In memscan, filter by 'test_app' and select this PID."
echo "Change values here to test scanning."
echo ""
exec ./test_app
