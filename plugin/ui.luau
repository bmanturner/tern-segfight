-- The pane: draws the host half's model and plays matches.

local pages = require("pages")
local parts = require("parts")
local player = require("player")

local view = tern.kit.view()
local model
local size = { width = 720, height = 640 }
local claimed = false -- the player's keys are taken
local asked -- the event a confirmation is for
local root_key, probe_key
local pressed -- the button clicked last

local draw

local tools = {
	confirm = function(ui, key, options, event)
		asked = event
		ui.confirm(key, options)
	end,
}

function draw(ui)
	if not model then
		return
	end
	local playing = model.screen == "match" and model.film ~= nil
	if playing then
		player.update(ui, model, draw)
	elseif player.showing() then
		player.close(ui)
	end
	table.clear(parts.buttons)
	view.render(ui, "", nil, function(top)
		local root = tern.kit.el(top, "root", "section", { class = "sg-root", tabindex = "0" })
		root_key = root.key
		local probe = tern.kit.el(root, "probe", "div", {
			class = "sg-probe",
			["aria-hidden"] = "true",
			on = {
				scroll = function(ui, ev)
					local width = math.min(ev.clientWidth or 0, 1080) - 40
					-- While screens change places it can report nothing.
					if width > 100 and (width ~= size.width or ev.clientHeight ~= size.height) then
						size.width, size.height = width, ev.clientHeight
						draw(ui)
					end
				end,
			},
		})
		probe_key = probe.key
		parts.el(probe, "inner", "div", "sg-probe-inner")
		-- A new page for every visit, so that nothing carries over.
		local page = parts.el(root, `page{model.visit}`, "div", "sg-page")
		if model.screen ~= "menu" then
			local bar = parts.el(page, "top", "div", "sg-top")
			parts.back(bar)
		end
		if playing then
			player.render(page, model, size, draw)
		elseif pages[model.screen] then
			pages[model.screen](page, model.view, model, tools)
		else
			parts.notes(page, model)
		end
	end)
	-- A probe scrolled to its end reports the pane's size whenever that has changed.
	ui.scroll(probe_key, 99999, 99999)
	if playing then
		player.rendered(ui)
	end
	if pressed and not parts.buttons[pressed] then
		-- It is gone and took the focus along, and without that no key arrives.
		pressed = nil
		ui.focus(root_key)
	end
	if playing ~= claimed then
		claimed = playing
		for key, action in { space = "play", left = "earlier", right = "later" } do
			if playing then
				ui.shortcut(root_key, key, action)
			else
				ui.shortcut(root_key, key)
			end
		end
	end
end

return {
	mount = function(ui, first)
		model = first
		draw(ui)
		ui.shortcut(root_key, "escape", "back")
		ui.focus(root_key)
	end,

	update = function(ui, newest)
		model = newest
		draw(ui)
	end,

	event = function(ui, ev)
		if ev.ev == "shortcut" then
			if ev.value == "back" then
				ui.send(ev.key, "back", "")
			elseif ev.value == "play" then
				player.toggle(ui, draw)
			elseif ev.value == "earlier" then
				player.nudge(ui, -1, draw)
			elseif ev.value == "later" then
				player.nudge(ui, 1, draw)
			end
		elseif ev.ev == "confirm" then
			if ev.value == "confirm" and asked then
				ui.send(ev.key, asked, "")
			end
			asked = nil
		else
			if ev.ev == "click" then
				pressed = ev.key
			end
			view.event(ui, ev)
		end
	end,
}
