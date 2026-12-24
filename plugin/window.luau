--!strict
-- Window half: the palette command, opening the player's agent, and noticing when the player returns
-- to the game. Only this half can open panes, so the host half asks through a `segfight://` link; see
-- `tickets` in host.luau.

local GAME = tern.plugin.id .. ".game"

tern.command({
	id = "open",
	title = "Segfight: Open",
	run = function(cx)
		cx:new_block(GAME, nil, "below")
	end,
})

local function is_game(cx: WindowCx, pane: number?): boolean
	local info = if pane then cx.session:pane(pane) else nil
	return info ~= nil and info.kind == "plugin" and info.block == GAME
end

-- Tells the player when their agent program is not installed: Tern itself only shows a shell error.
local function check_started(pane: number, command: string)
	tern.timer(2500, function(cx: WindowCx?)
		for _, agent in if cx then cx.agents:list() else {} do
			if agent.pane == pane and agent.exited == 127 then
				(cx :: WindowCx):toast(
					"error",
					`{command} is not installed`,
					"Pick your agent in Tern's settings, or open the warrior's folder in it yourself."
				)
			end
		end
	end)
end

-- Shows the agent already running in `dir`, or opens one beside the game, and passes on `say`.
local function show_agent(cx: WindowCx, pane: number, dir: string, say: string?)
	for _, agent in cx.agents:list() do
		if agent.state ~= "exited" and agent.cwd == dir then
			cx.layout:focus(agent.pane)
			if say and not pcall(function()
				cx.agents:ask(agent.pane, say)
			end) then
				cx:toast("error", "Your agent did not get the message", "It may still have one waiting.")
			end
			return
		end
	end
	local command = cx.settings:get("agent_command")
	if type(command) ~= "string" or command == "" then
		command = "omp"
	end
	local ok, opened = pcall(function(): number?
		if say then
			cx.layout:focus(pane)
			return cx.agents:start({ prompt = say, cwd = dir, command = command, how = "split" })
		end
		return cx.layout:split(pane, "right", { cwd = dir, command = command }, { focus = true })
	end)
	if ok and opened then
		check_started(opened, command)
	else
		cx:toast("error", "Your agent could not be opened", if ok then nil else tostring(opened))
	end
end

-- Back from a file or an agent, the player wants to see what changed there.
tern.on("focus", function(ev: FocusEvent, cx: WindowCx)
	if is_game(cx, ev.pane) then
		cx.hosts:send(nil, { returned = true })
	end
end)

tern.route.link(function(link: LinkRequest, cx: WindowCx): RouteDecision?
	local request = link.url:match("^segfight://(.*)$")
	if not request then
		return nil
	end
	local ticket = request:match("^agent/(%x+)$")
	local pane = link.pane
	if ticket and pane and is_game(cx, pane) then
		cx.hosts:send(nil, { ticket = ticket }):next(function(wanted: any, why: string?, later: WindowCx?)
			if later and wanted and type(wanted.dir) == "string" then
				show_agent(later, pane, wanted.dir, wanted.say)
			elseif later and why then
				later:toast("error", "Your agent could not be opened", why)
			end
		end)
	end
	return { handled = true }
end)
