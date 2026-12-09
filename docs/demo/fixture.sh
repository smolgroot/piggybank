#!/bin/sh
# Deterministic ~500 byte "test run" output, above piggybank's 256 byte minimum.
i=1
while [ $i -le 12 ]; do
  printf 'test suite::case_%02d ... ok (%d ms)\n' "$i" $((i * 7))
  i=$((i + 1))
done
echo 'test result: ok. 12 passed; 0 failed'
