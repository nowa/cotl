-- The programs of src/programs.cotl in Lua, each written as its cotl is. Lua has no
-- patterns with a choice, no JSON, no hashes and no times of its own, so those are left out.
--
--     reference.lua DATA TIMINGS      the least of so many timings, in nanoseconds a thing
--
-- DATA is a file that returns what `cotl-bench data` prints, as a table.
local given = dofile(arg[1])
local timings = tonumber(arg[2])
local of = {}

function of.cond(folder, job, mode)
  local vim = false
  for _, word in ipairs(job) do
    if word == "vim" then vim = true break end
  end
  return folder:sub(1, 5) == "/srv/" and not vim and mode == "normal"
end

function of.sum_of(n)
  local s, i = 0, 0
  while i < n do
    s = s + i
    i = i + 1
  end
  return s
end

local function fib(n)
  if n < 2 then return n end
  return fib(n - 1) + fib(n - 2)
end
of.fib = fib

function of.words(items)
  local counts, n = {}, 0
  for _, w in ipairs(items) do
    if not counts[w] then n = n + 1 end
    counts[w] = (counts[w] or 0) + 1
  end
  return n
end

function of.append(items)
  local out = {}
  for _, w in ipairs(items) do out[#out + 1] = w end
  return #out
end

-- A text that grows by `..` is copied at each step: a table is how Lua joins many.
function of.join_of(items)
  local out = {}
  for _, w in ipairs(items) do out[#out + 1] = w end
  return table.concat(out):sub(1, 1) == "w"
end

function of.fields(log)
  local n = 0
  for _, line in ipairs(log) do
    local f = {}
    for word in line:gmatch("[^ ]+") do f[#f + 1] = word end
    if f[8] == "500" then n = n + 1 end
  end
  return n
end

function of.records(files)
  local large = {}
  for _, f in ipairs(files) do
    if f.size > 2048 then
      large[#large + 1] = { name = f.name, kb = f.size // 1024, kind = f.kind }
    end
  end
  local groups, sums = {}, {}
  for _, f in ipairs(large) do
    local g = groups[f.kind]
    if not g then
      g = { kind = f.kind, kb = 0 }
      groups[f.kind] = g
      sums[#sums + 1] = g
    end
    g.kb = g.kb + f.kb
  end
  return #sums
end

function of.order(files)
  local sorted = { table.unpack(files) }
  table.sort(sorted, function(a, b) return a.size < b.size end)
  return sorted[1].size
end

function of.texts(files)
  local n = 0
  for _, f in ipairs(files) do
    n = n + #string.format("%s: %d KB of %s", f.name, f.size // 1024, f.kind:upper())
  end
  return n
end

function of.axis(files)
  local s = 0
  for _, f in ipairs(files) do s = s + math.log(f.size + 1, 10) end
  return s
end

function of.halved(files)
  local s = 0
  for _, f in ipairs(files) do s = s + 0.5 ^ (f.size / 100000) end
  return s
end

-- Lua has the angle of a point in the function that the others call `atan2`.
function of.circle(files)
  local s = 0
  for _, f in ipairs(files) do s = s + math.atan(math.sin(f.size), math.cos(f.size)) end
  return s
end

function of.ranged(n)
  local s = 0
  for i = 0, n - 1 do s = s + i end
  return s
end

local function added(a, b)
  return a + b
end

local function is_under(a, b)
  return a < b
end

function of.untyped(n)
  local s, i = 0, 0
  while is_under(i, n) do
    s = added(s, i)
    i = added(i, 1)
  end
  return s
end

function of.kinds(files)
  local s = 0
  for _, f in ipairs(files) do
    if f.kind == "file" then
      s = s + f.size // 4096 + 1
    elseif f.kind == "folder" then
      s = s + 1
    elseif f.kind ~= "link" then
      error(f.kind)
    end
  end
  return s
end

function of.frames(stream)
  local at, count = 1, 0
  while at <= #stream do
    local size = string.unpack(">I4", stream, at)
    if stream:byte(at + 4) == 1 then count = count + 1 end
    at = at + 4 + size
  end
  return count
end

-- The bytes of a text in base64.
local function decoded(text)
  local places = {}
  local letters = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
  for at = 1, 64 do places[letters:sub(at, at)] = at - 1 end
  local _, missing = text:gsub("=", "=")
  local bytes = text:gsub("(.)(.)(.)(.)", function(a, b, c, d)
    local three = places[a] << 18 | places[b] << 12 | (places[c] or 0) << 6 | (places[d] or 0)
    return string.pack(">I3", three)
  end)
  return bytes:sub(1, #bytes - missing)
end

local function least(name, things, rounds, ...)
  local best = math.huge
  for _ = 1, timings do
    local clock = os.clock()
    for _ = 1, rounds do of[name](...) end
    best = math.min(best, os.clock() - clock)
  end
  print(string.format("%s %.3f", name, best * 1e9 / (rounds * things)))
end

least("cond", 1, 10000, given.folder, given.job, given.mode)
least("sum_of", 100000, 4, 100000)
least("fib", 21891, 10, 20)
least("words", #given.items, 10, given.items)
least("append", #given.items, 10, given.items)
least("join_of", #given.items, 10, given.items)
least("fields", #given.log, 10, given.log)
least("records", #given.files, 10, given.files)
least("order", #given.files, 10, given.files)
least("texts", #given.files, 10, given.files)
least("axis", #given.files, 10, given.files)
least("halved", #given.files, 10, given.files)
least("circle", #given.files, 10, given.files)
least("ranged", 100000, 4, 100000)
least("untyped", 100000, 4, 100000)
least("kinds", #given.files, 10, given.files)
least("frames", 2048, 10, decoded(given.stream))
