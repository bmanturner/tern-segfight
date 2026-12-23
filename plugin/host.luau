--!strict
-- Host half: connects the panes, the helper and the ladder's server to lib/app, which decides
-- everything.

local app = require("./lib/app")

local HELPER = "bin/segfight"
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
		local headers: { [string]: string } = { ["User-Agent"] = "segfight-plugin/0.1.0" }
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
	render = function()
		for _, cx in blocks do
			cx:render()
		end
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

tern.on("message", function(ev: HostMessage): any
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
		game.event(state, ev.ev, ev.value or "")
		for _, block in blocks do
			block:render()
		end
	end,
	resize = function(state, cols, rows, cx)
		state.size = `{cols}x{rows}`
		cx:render()
	end,
	title = function()
		return "Segfight"
	end,
})
