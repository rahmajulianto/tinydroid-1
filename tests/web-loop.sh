#!/bin/bash
# web-loop.sh <runs>: tests/web.sh again and again; of the runs that fail it prints what the browser and the page have said to each other
cd "$(dirname "$0")/.."; bad=0
for i in $(seq $1); do
  # as on a computer that has just started: the first run is the one that fails
  sync; echo 3 | sudo tee /proc/sys/vm/drop_caches > /dev/null
  P=quick bash tests/web.sh --prop debug.web=1 > /tmp/out.txt 2>&1 && { echo "LOOP $i ok $(tail -1 /tmp/out.txt)"; continue; }
  bad=$((bad + 1)); echo "LOOP $i FAILED $(grep -a -m3 FAILED /tmp/out.txt | cut -c1-150 | tr '\n' '|')"
  sed -n '/Uji: cookies: /,/Uji: as high as its page: /p' /tmp/web.log | grep -aE 'creencast|setDevice|scrollTo|tinydroid_say|its page|loadEvent|frameNavig|web: |Exception' \
    | sed -E 's/"offsetTop":0,"pageScaleFactor":1,//; s/"scrollOffsetX":0,//; s/,"sessionId":"[0-9A-F]+"\}//; s/"timestamp":[0-9]+(\.[0-9]*)?//; s/\{"method":"//; s/,"executionContextId":[0-9]+//; s/"(name|url)":"(tinydroid_say|data:[^"]*)",?//' | cut -c1-210 | sed 's/^/  LOG /'
done
echo "LOOP bad $bad of $1, $2, refused in the last run: $(grep -a -c 'already active' /tmp/web.log)"
