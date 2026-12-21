-- Says what Neovim has from the server for the files of a folder, with the lines of
-- the README as its settings: a line for each thing, into a file.
--
--   nvim --headless -u SETTINGS -i NONE -n \
--     --cmd "let g:folder = 'FOLDER' | let g:kept = 'FILE'" -c 'luafile nvim.lua'
local folder, out = vim.g.folder, {}

local function say(line)
  out[#out + 1] = line
end

local function short(name)
  return name:sub(#folder + 2)
end

-- Waits, for no longer than ten seconds, until something holds.
local function wait(holds)
  return vim.wait(10000, holds, 20)
end

local function asked()
  local version = vim.version()
  say(('version: %d.%d.%d'):format(version.major, version.minor, version.patch))

  vim.cmd.edit(vim.fn.fnameescape(folder .. '/wrong.cotl'))
  local client
  wait(function()
    client = vim.lsp.get_clients({ bufnr = 0 })[1]
    return client ~= nil and client.initialized
  end)
  if not client then
    say('server: none')
    return
  end
  local open = vim.tbl_map(function(held)
    return vim.uri_to_fname(held.uri)
  end, client.workspace_folders or {})
  say('server: ready, for ' .. (#open == 1 and open[1] == folder and 'the folder of the file' or #open .. ' folders'))
  wait(function()
    return #vim.diagnostic.get(0) > 0
  end)
  for _, found in ipairs(vim.diagnostic.get(0)) do
    say(('diagnostic: %d:%d, %s [%s]: %s'):format(found.lnum, found.col, found.source, found.code, found.message))
  end

  -- The name `double`, which `lib.cotl` gives and `user.cotl` uses.
  local function on_the_name()
    vim.cmd.edit(vim.fn.fnameescape(folder .. '/user.cotl'))
    vim.api.nvim_win_set_cursor(0, { 2, 13 })
  end
  on_the_name()
  vim.lsp.buf.definition()
  wait(function()
    return short(vim.api.nvim_buf_get_name(0)) == 'lib.cotl'
  end)
  local at = vim.api.nvim_win_get_cursor(0)
  say(('given: %s %d:%d'):format(short(vim.api.nvim_buf_get_name(0)), at[1], at[2]))

  on_the_name()
  local uses
  vim.lsp.buf.references(nil, {
    on_list = function(list)
      uses = list.items
    end,
  })
  wait(function()
    return uses ~= nil
  end)
  local places = {}
  for _, use in ipairs(uses or {}) do
    places[#places + 1] = ('%s %d:%d'):format(short(use.filename), use.lnum, use.col)
  end
  say('uses: ' .. table.concat(places, ', '))

  -- A name that the file has already: what the editor tells the person.
  local told
  local notify = vim.notify
  vim.notify = function(message)
    told = message
  end
  vim.lsp.buf.rename('size')
  wait(function()
    return told ~= nil
  end)
  vim.notify = notify
  say('refused: ' .. tostring(told))

  vim.lsp.buf.rename('twice')
  local function second(name)
    local buffer = vim.fn.bufadd(folder .. '/' .. name)
    vim.fn.bufload(buffer)
    return vim.api.nvim_buf_get_lines(buffer, 1, 2, false)[1] or ''
  end
  wait(function()
    return second('user.cotl'):find('twice', 1, true) ~= nil
  end)
  say(('renamed: %s | %s | %s'):format(second('lib.cotl'), second('user.cotl'), second('far.cotl')))

  -- A file that is not in the layout: the server lays it out, whatever the editor is
  -- set to for tabs.
  vim.cmd.edit(vim.fn.fnameescape(folder .. '/loose.cotl'))
  vim.bo.expandtab = false
  vim.bo.tabstop = 8
  wait(function()
    return #vim.lsp.get_clients({ bufnr = 0 }) > 0
  end)
  vim.lsp.buf.format({ async = false, timeout_ms = 10000 })
  say('laid out: ' .. table.concat(vim.api.nvim_buf_get_lines(0, 0, -1, false), ' | '))
end

local done, why = pcall(asked)
if not done then
  say('stopped: ' .. tostring(why))
end
vim.fn.writefile(out, vim.g.kept)
vim.cmd('qall!')
