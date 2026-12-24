-- The pane: draws the host half's model and plays matches.

local lettering = require("lettering")
local pages = require("pages")
local parts = require("parts")
local player = require("player")

local view = tern.kit.view()
local model
local size = { width = 720, height = 640 }
local still = false -- the system asks for less motion; the player's own switch is `model.calm`
local claimed = false -- the player's keys are taken
local asked -- the event a confirmation is for
local root_key, probe_key
local pressed -- the button clicked last

-- The line on the menu's roof edge. It rests after a while: nobody reads it for the fifth time.
local RUN = 90 -- seconds
local running, moved = nil, 0

local function strip(ui)
	local shown = if model.screen == "menu" then pages.strip else nil
	local function show(time)
		ui.canvas(pages.strip.key, lettering.scroll(pages.strip.text, size.width, 17, "--accent", moved, time))
	end
	if shown and not size.calm and moved < RUN * 70 then
		if not running then
			running = ui.every(33, function(ui)
				moved += 70 * 0.033
				show(moved / 60)
				if moved >= RUN * 70 then
					ui.cancel(running)
				end
			end)
		end
	elseif running then
		ui.cancel(running)
		running = nil
	end
	if shown then
		show(moved / 60)
	end
end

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
	size.calm = model.calm or still
	if playing then
		player.update(ui, model, size.width, size.calm, draw)
	elseif player.showing() then
		player.close(ui)
	end
	table.clear(parts.buttons)
	parts.width = size.width
	view.render(ui, "", nil, function(top)
		local root = tern.kit.el(top, "root", "section", { class = "sg-root", tabindex = "0" })
		root_key = root.key
		local probe = tern.kit.el(root, "probe", "div", {
			class = "sg-probe",
			["aria-hidden"] = "true",
			on = {
				scroll = function(ui, ev)
					local width = math.min(ev.clientWidth or 0, 1080) - 40
					-- See `.sg-probe-inner` in the style sheet.
					local less = (ev.scrollWidth or math.huge) < (ev.clientWidth or 0) * 2.5
					-- While screens change places it can report nothing.
					if width > 100 and (width ~= size.width or ev.clientHeight ~= size.height or less ~= still) then
						size.width, size.height, still = width, ev.clientHeight, less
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
			if playing then
				player.views(bar)
			end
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
	strip(ui)
	if pressed and not parts.buttons[pressed] then
		-- It is gone and took the focus along, and without that no key arrives.
		pressed = nil
		ui.focus(root_key)
	end
	if playing ~= claimed then
		claimed = playing
		for key, action in { space = "play", left = "earlier", right = "later", c = "view" } do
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
				-- A button with the focus takes the space bar as a click.
				if not parts.buttons[ev.target] then
					player.toggle(ui, draw)
				end
			elseif ev.value == "view" then
				local next = player.next_view()
				if next then
					ui.send(ev.key, "camera", next)
				end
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
				-- After a click with the mouse the keys belong to the match again.
				if claimed and ev.clicks > 0 then
					ui.focus(root_key)
				end
			end
			view.event(ui, ev)
		end
	end,
}
