" A file of cotl is known by its name, and a script by its first line.
autocmd BufRead,BufNewFile *.cotl setfiletype cotl
autocmd BufRead,BufNewFile * if getline(1) =~# '^#!.*\<cotl\>' | setfiletype cotl | endif
