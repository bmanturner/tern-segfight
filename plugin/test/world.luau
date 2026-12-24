--!strict
-- A pretend outside for lib/app: the test answers the helper, the server and the clock by hand.

local app = require("../lib/app")

local world = {}

local function rules(id: string, more: any?): any
	local set = {
		id = id,
		name = id,
		summary = "",
		core_size = 8000,
		max_length = 100,
		max_turns = 80000,
		max_processes = 8000,
		fighters = 2,
	}
	for key, value in more or {} do
		(set :: any)[key] = value
	end
	return set
end

world.home = {
	warriors = { { name = "Dwarf", length = 4, fits = { "classic", "crowd" }, dir = "/home/Dwarf" } },
	practice = {
		{ name = "Paper", strategy = "", fits = { "classic", "crowd" } },
		{ name = "Stone", strategy = "", fits = { "classic", "crowd" } },
		{ name = "Imp", strategy = "", fits = { "classic" } },
	},
	rivals = {},
	replays = {},
	rules = { rules("classic"), rules("crowd", { fighters = 3 }) },
}

world.ladders = {
	ladders = {
		{ id = "classic", ladder = "classic", rules = rules("classic"), warriors = 3 },
		{ id = "week-2", ladder = "weekly", rules = rules("crowd", { fighters = 3 }), warriors = 3, ends_at = 90000 },
	},
	past_weeks = {},
}

function world.new()
	local self = { helper = {}, asked = {}, timers = {}, told = {}, clock = 1000, kept = {} } :: any

	-- Takes the oldest open request that starts with these words and answers it.
	function self.help(words: string, ok: boolean, answer: any)
		for i, request in self.helper do
			if table.concat(request.args, " "):sub(1, #words) == words then
				table.remove(self.helper, i)
				request.done(ok, answer)
				return request
			end
		end
		error(`nobody asked the helper for "{words}"`)
	end
	function self.answer(request: string, status: number, answer: any, text: string?)
		for i, asked in self.asked do
			if (`{asked.method} {asked.path}`):sub(1, #request) == request then
				table.remove(self.asked, i)
				asked.done(status, answer, text or "")
				return asked
			end
		end
		error(`nobody asked the ladder for "{request}"`)
	end
	-- Lets the oldest timer ring.
	function self.ring()
		local timer = table.remove(self.timers, 1) :: any
		self.clock += timer.ms / 1000
		timer.fn()
	end

	self.game = app.new({
		helper = function(args, stdin, done)
			table.insert(self.helper, { args = args, stdin = stdin, done = done })
		end,
		ask = function(method, path, token, body, done)
			table.insert(self.asked, { method = method, path = path, token = token, body = body, done = done })
		end,
		after = function(ms, fn)
			table.insert(self.timers, { ms = ms, fn = fn })
		end,
		watched = function()
			return true
		end,
		now = function()
			return self.clock
		end,
		encode = function(value)
			return value
		end,
		render = function() end,
		updates = function()
			return self.updates
		end,
		open_agent = function(ticket, dir, say)
			table.insert(self.told, { ticket = ticket, dir = dir, say = say })
		end,
		open = function(what)
			table.insert(self.told, what)
		end,
		browse = function(url)
			table.insert(self.told, url)
		end,
		copy = function() end,
		remember = function(key, value)
			self.kept[key] = value
		end,
		recall = function(key)
			return self.kept[key]
		end,
	})
	self.pane = self.game.init(nil)
	self.help("state", true, world.home)
	self.answer("GET /v1/ladders", 200, world.ladders)

	function self.view()
		return self.game.model(self.pane).view
	end
	function self.send(name: string, value: string?)
		self.game.event(self.pane, name, value or "")
	end
	return self
end

return world
