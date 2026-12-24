" Vim filetype plugin
" Language: cotl
"
" What Vim is told of a file of cotl beside its colours: how a comment is written,
" and that a level is two spaces, as `cotl fmt` lays a file out. Who sets
" `g:cotl_recommended_style` to 0, or `g:filetype_recommended_style` for every
" type, keeps the levels that are set elsewhere (`:help ft_recommended_style`).

if exists('b:did_ftplugin')
  finish
endif
let b:did_ftplugin = 1

setlocal comments=:#
setlocal commentstring=#\ %s
setlocal formatoptions-=t formatoptions+=croql

let b:undo_ftplugin = 'setlocal comments< commentstring< formatoptions<'

if get(g:, 'cotl_recommended_style', get(g:, 'filetype_recommended_style', 1))
  setlocal expandtab shiftwidth=2 softtabstop=2
  let b:undo_ftplugin .= ' expandtab< shiftwidth< softtabstop<'
endif
