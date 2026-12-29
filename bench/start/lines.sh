# Goes through a file line by line, as lines.cotl.
longest=0
while IFS= read -r line; do
  if [ "${#line}" -gt "$longest" ]; then longest=${#line}; fi
done < "$1"
