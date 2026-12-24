--!strict
-- Host half: connects the panes, the helper and the ladder's server to lib/app, which decides
-- everything.

local app = require("./lib/app")
local update = require("./lib/update")

local HELPER = "bin/segfight"
local VERSION = update.version(tern.fs.read(tern.plugin.dir .. "/plugin.toml")) or "0.0.0"
-- How long nobody has touched a pane before one may be interrupted.
local QUIET = 10 * 60 -- s
local LINUX = tern.runtime.os == "linux"
-- What the window half may ask for once, by ticket: opening an agent somewhere, with something to say.
-- Any page or terminal can hold a `segfight://` link, so a link carries nothing but the ticket, which
-- only the pane that was just clicked can know.
local tickets: { [string]: { dir: string, say: string? } } = {}
-- Tests point this elsewhere through the environment.
local SERVER = tern.getenv("SEGFIGHT_SERVER") or "https://segfight.foglet.io"

local blocks: { [any]: BlockCx } = {}
local open: { [any]: boolean } = {} -- the states of open panes
local acting: BlockCx? = nil -- the pane whose event is being handled
local acting_window: string? = nil -- the window that sent it
local touched = os.time() -- when a player last did something in a pane

-- Runs `fn` later on behalf of the pane that is acting now.
local function on_behalf(fn: (...any) -> ()): (...any) -> ()
	local cx, window = acting, acting_window
	return function(...)
		acting, acting_window = cx, window
		fn(...)
	end
end

local function run(argv: { string }, stdin: string?, done: (result: any) -> ())
	-- `run` raises when the program itself is missing.
	local ok, why = pcall(tern.process.run, argv, { cwd = ".", stdin = stdin, timeout_ms = 60_000 }, on_behalf(done))
	if not ok then
		done({ status = -1, stdout = "", stderr = tostring(why) })
	end
end

local function render()
	for _, cx in blocks do
		cx:render()
	end
end

-- Set below, when this copy can be updated.
local updates: any = nil

local game = app.new({
	helper = function(args, stdin, done)
		local argv = { HELPER, "--home", tern.plugin.data, "plugin" }
		for _, arg in args do
			table.insert(argv, arg)
		end
		run(argv, stdin, function(result)
			if result.status == 0 then
				done(true, tern.json.decode(result.stdout))
			elseif result.timed_out then
				done(false, "This took too long, so it was stopped.")
			else
				local why = result.stderr:gsub("%s+$", "")
				done(false, if why == "" then "Segfight's program stopped without saying why." else why)
			end
		end)
	end,

	ask = function(method, path, token, body, done)
		local headers: { [string]: string } = { ["User-Agent"] = `segfight-plugin/{VERSION}` }
		if token then
			headers.Authorization = `Bearer {token}`
		end
		if body then
			headers["Content-Type"] = "application/json"
		end
		tern.fetch(
			SERVER .. path,
			{
				method = method,
				headers = headers,
				body = if body then tern.json.encode(body) elseif method == "GET" then nil else "",
				-- Longer than the server takes at most, or the answer that ends a sign-in could get lost.
				timeout_ms = 25_000,
			},
			on_behalf(function(result)
				local ok, answer = pcall(tern.json.decode, result.body)
				done(result.status, if ok then answer else nil, result.body)
			end)
		)
	end,

	after = function(ms, fn)
		tern.timer(ms, on_behalf(fn))
	end,
	watched = function(state)
		return open[state] == true
	end,
	now = os.time,
	encode = tern.json.encode,
	render = render,
	updates = function()
		return updates
	end,

	-- Only the window half can open agents.
	open_agent = function(ticket, dir, say)
		tickets[ticket] = { dir = dir, say = say }
		tern.timer(30_000, function()
			tickets[ticket] = nil
		end)
		;(acting :: BlockCx):open(`segfight://agent/{ticket}`, { window = acting_window })
	end,
	open = function(path)
		(acting :: BlockCx):open(path, { window = acting_window })
	end,
	-- The player's own browser knows their GitHub login; a Tern block may not.
	browse = function(url)
		run(if LINUX then { "/usr/bin/env", "xdg-open", url } else { "/usr/bin/open", url }, nil, function() end)
	end,
	copy = function(text)
		(acting :: BlockCx):copy(text)
	end,
	remember = tern.kv.set,
	recall = tern.kv.get,
})
game.start()

local function origin(): update.Origin?
	local record = tern.plugin.dir .. "/.tern-origin.json"
	if not tern.fs.exists(record) then
		return nil
	end
	local ok, parsed = pcall(tern.json.decode, tern.fs.read(record))
	return if ok then update.origin(parsed) else nil
end

local from = origin()
if from then
	updates = update.new({
		own = VERSION,
		origin = from,
		look = function(address, done)
			tern.fetch(address, { timeout_ms = 15_000 }, function(result)
				done(if result.status == 200 then result.body else nil)
			end)
		end,
		install = function(source, done)
			-- The daemon's PATH may lack `tern`; these are where Tern puts it.
			local home = tern.getenv("HOME") or ""
			local path = `{tern.getenv("PATH") or "/usr/bin:/bin"}:/Applications/Tern.app/Contents/MacOS:{home}/.local/bin:/usr/local/bin:/opt/homebrew/bin`
			local ok, why = pcall(
				tern.process.run,
				{ "/usr/bin/env", "tern", "plugin", "install", source, "--force" },
				-- Nobody is there to type a password.
				{ env = { PATH = path, GIT_TERMINAL_PROMPT = "0" }, timeout_ms = 180_000 },
				function(result)
					done(
						result.status == 0,
						if result.timed_out then "it took too long." else result.stderr:match("[^\n]+") or "nobody said why."
					)
				end
			)
			if not ok then
				done(false, tostring(why))
			end
		end,
		quiet = function()
			for state in open do
				if state.busy or os.time() - touched < QUIET then
					return false
				end
			end
			return not game.signing_in()
		end,
		after = function(ms, fn)
			tern.timer(ms, fn)
		end,
		now = os.time,
		remember = tern.kv.set,
		recall = tern.kv.get,
		render = render,
	})
	updates.start()
end

tern.on("message", function(ev: HostMessage): any
	if ev.data.returned then
		game.returned()
		return {}
	end
	local ticket = ev.data.ticket
	local wanted = if type(ticket) == "string" then tickets[ticket] else nil
	if wanted then
		tickets[ticket] = nil
	end
	return wanted or {}
end)

tern.block.define("game", {
	init = function(cx, _args, saved)
		blocks[cx.pane] = cx
		acting = cx
		local state = game.init(saved)
		open[state] = true
		return state
	end,
	save = game.save,
	model = game.model,
	unmount = function(state, cx)
		blocks[cx.pane] = nil
		open[state] = nil
	end,
	event = function(state, ev, cx)
		acting, acting_window = cx, ev.window
		touched = os.time()
		game.event(state, ev.ev, ev.value or "")
		render()
	end,
	resize = function(state, cols, rows, cx)
		state.size = `{cols}x{rows}`
		cx:render()
	end,
	title = function()
		return "Segfight"
	end,
})
