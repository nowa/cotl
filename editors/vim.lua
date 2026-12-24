-- Says of each file of a list what the syntax of Vim takes its bytes for: a line
-- with the path, and under it a line for each run of bytes that has a group, with
-- where it begins, where it ends and the name of the group.
--
--   nvim --headless -u NONE -i NONE -n \
--     --cmd "let &runtimepath = 'FOLDER,' . &runtimepath" -l vim.lua LIST
vim.o.swapfile = false
vim.o.synmaxcol = 0
vim.cmd('syntax on')
local out = {}
for path in io.lines(arg[1]) do
  -- As the bytes are: a line ends at a line feed and nowhere else.
  vim.cmd('silent edit ++bin ' .. vim.fn.fnameescape(path))
  vim.bo.syntax = 'cotl'
  out[#out + 1] = path
  local before = 0
  for number = 1, vim.fn.line('$') do
    local length = #vim.fn.getline(number)
    local group, from = '', 0
    for column = 1, length + 1 do
      local name = ''
      if column <= length then
        name = vim.fn.synIDattr(vim.fn.synID(number, column, 1), 'name')
      end
      if name ~= group then
        if group ~= '' then
          out[#out + 1] = ('  %d %d %s'):format(before + from, before + column - 1, group)
        end
        group, from = name, column - 1
      end
    end
    before = before + length + 1
  end
  vim.cmd('silent bwipeout!')
end
io.write(table.concat(out, '\n'), '\n')
