vim9script
# What `check.py` beside this file asks of a Vim that has the folder `vim/` on its
# path:
#
#   vim -N -u NONE -i NONE -n --not-a-term -T dumb --cmd 'set runtimepath^=FOLDER' \
#     --cmd 'let g:list = "LIST" | let g:said = "OUT"' -S vim.vim
#   vim -N -u NONE -i NONE -n --not-a-term -T dumb --cmd 'set runtimepath^=FOLDER' \
#     --cmd 'let g:folder = "FOLDER" | let g:kept = "OUT"' -S vim.vim
#
# With a list, it says of each file of the list what the syntax of Vim takes its
# bytes for, as `vim.lua` has Neovim say it, and in the same lines: a line with the
# path, and under it a line for each run of bytes that has a group, with where it
# begins, where it ends and the name of the group.
#
# With a folder, it says, a line for each, what Vim does with the files that the
# check has put there: the type that it takes each for, how a comment is written,
# how a comment that is too long is broken, and what the command of the package
# `comment` makes of a line. The check knows what each line is to be, but for the
# first, which is the version of the Vim.
#
# The check starts Vim with no locale, where it takes a file for Latin-1. A file of
# cotl is UTF-8, and so is the Vim of who writes one.
set encoding=utf-8
set noswapfile
set synmaxcol=0
syntax on

def Said(list: string, into: string)
  var out: list<string> = []
  for path in readfile(list)
    # As the bytes are: a line ends at a line feed and nowhere else.
    execute 'silent edit ++bin ' .. fnameescape(path)
    &l:syntax = 'cotl'
    out->add(path)
    var before = 0
    for number in range(1, line('$'))
      var length = strlen(getline(number))
      var group = ''
      var from = 0
      for column in range(1, length + 1)
        var name = column <= length ? synIDattr(synID(number, column, 1), 'name') : ''
        if name != group
          if group != ''
            out->add(printf('  %d %d %s', before + from, before + column - 1, group))
          endif
          group = name
          from = column - 1
        endif
      endfor
      before += length + 1
    endfor
    silent bwipeout!
  endfor
  writefile(out, into)
enddef

def Kept(folder: string, into: string)
  var out: list<string> = [printf('version: %d.%d.%d', v:version / 100, v:version % 100, v:versionlong % 10000)]
  filetype plugin on
  for name in ['items.cotl', 'script', 'other']
    execute 'silent edit ' .. fnameescape(folder .. '/' .. name)
    out->add(printf('%s: filetype=%s syntax=%s', name, &filetype, &syntax))
  endfor
  execute 'silent edit ' .. fnameescape(folder .. '/long.cotl')
  out->add(printf('comments=%s commentstring=%s', &comments, &commentstring))
  setlocal textwidth=40
  normal! gqq
  out->extend(getline(1, '$')->map((_, line) => 'gq: ' .. line))
  # A new line after a comment goes on with the comment.
  execute "normal! 2Goa\<CR>b"
  out->extend(getline(3, 4)->map((_, line) => 'o: ' .. line))
  silent edit!
  packadd comment
  execute 'silent edit ' .. fnameescape(folder .. '/items.cotl')
  normal 2Ggcc
  out->add('gcc: ' .. getline(2))
  normal gcc
  out->add('gcc again: ' .. getline(2))
  writefile(out, into)
enddef

if exists('g:list')
  Said(g:list, g:said)
endif
if exists('g:folder')
  Kept(g:folder, g:kept)
endif
qall!
