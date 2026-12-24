//! `cjson.encode` and `cmsgpack.unpack` as C functions of Lua's own, for the
//! values nearly every script gives them.
//!
//! Each job BullMQ adds is one script that unpacks two MessagePack arguments
//! and writes one JSON document. Made of `mlua`'s values, a handle in Lua's
//! registry for each table, key and string, that was a quarter of the
//! script's time. Here the values stay on Lua's stack. What is not of the
//! usual kind (listed at [`write_json`] and [`push_msgpack`]) is left, as if
//! it had not been looked at, to the function `lua` made: it knows every
//! case, and raises the errors.
//!
//! As `redis.call` (`lua::bridge`): a Lua error leaves a C function by a jump
//! past everything in it, so nothing that needs dropping is alive where one
//! can be raised.

use mlua::ffi;
use mlua::prelude::*;
use std::cell::RefCell;
use std::ffi::{CStr, c_int};

/// The names, in Lua's registry, of the functions that know every case.
const EVERY_ENCODE: &CStr = c"__kividb_every_cjson_encode";
const EVERY_MAX_DEPTH: &CStr = c"__kividb_every_cjson_encode_max_depth";
const EVERY_UNPACK: &CStr = c"__kividb_every_cmsgpack_unpack";
/// There, once a script has set `cjson.encode_max_depth` below
/// [`DEPTH_MAX`]: every document is then for the function that counts.
const COUNTS_DEPTH: &CStr = c"__kividb_cjson_counts_depth";

/// How deep a value may nest to be done here.
const DEPTH_MAX: u32 = 32;

/// Put this module's functions in the libraries, in place of the ones they
/// hold, which are called for what these leave.
pub fn install(lua: &Lua, cjson: &LuaTable, cmsgpack: &LuaTable) -> LuaResult<()> {
    let here: [(&LuaTable, &str, &CStr, ffi::lua_CFunction); 3] = [
        (cjson, "encode", EVERY_ENCODE, cjson_encode),
        (
            cjson,
            "encode_max_depth",
            EVERY_MAX_DEPTH,
            cjson_encode_max_depth,
        ),
        (cmsgpack, "unpack", EVERY_UNPACK, cmsgpack_unpack),
    ];
    for (library, name, every, function) in here {
        let whole: LuaFunction = library.get(name)?;
        lua.set_named_registry_value(&every.to_string_lossy(), whole)?;
        // SAFETY: each keeps to the rules of a Lua C function (see the
        // module).
        library.set(name, unsafe { lua.create_c_function(function) }?)?;
    }
    Ok(())
}

/// Call the function of the registry `name` with this one's arguments, and
/// return its results.
unsafe fn every_case(state: *mut ffi::lua_State, name: &CStr) -> c_int {
    unsafe {
        let args = ffi::lua_gettop(state);
        ffi::luaL_checkstack(state, 2, std::ptr::null());
        ffi::lua_getfield(state, ffi::LUA_REGISTRYINDEX, name.as_ptr());
        ffi::lua_insert(state, 1);
        ffi::lua_call(state, args, ffi::LUA_MULTRET);
        ffi::lua_gettop(state)
    }
}

unsafe extern "C-unwind" fn cjson_encode_max_depth(state: *mut ffi::lua_State) -> c_int {
    unsafe {
        // Not a limit it takes as one: it raises the error, or takes it to
        // be a number this does not tell, and counts.
        let counts = ffi::lua_isinteger(state, 1) == 0
            || ffi::lua_tointeger(state, 1) < ffi::lua_Integer::from(DEPTH_MAX);
        let results = every_case(state, EVERY_MAX_DEPTH);
        ffi::luaL_checkstack(state, 2, std::ptr::null());
        if counts {
            ffi::lua_pushboolean(state, 1);
        } else {
            ffi::lua_pushnil(state);
        }
        ffi::lua_setfield(state, ffi::LUA_REGISTRYINDEX, COUNTS_DEPTH.as_ptr());
        results
    }
}

thread_local! {
    /// The document being written: kept, so that none is allocated for each,
    /// and so that no Lua error jumps past its end.
    static DOCUMENT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// A buffer grown past this is not kept.
const KEPT_DOCUMENT: usize = 64 * 1024;

unsafe extern "C-unwind" fn cjson_encode(state: *mut ffi::lua_State) -> c_int {
    unsafe {
        let args = ffi::lua_gettop(state);
        ffi::luaL_checkstack(state, 2, std::ptr::null());
        let counts = ffi::lua_getfield(state, ffi::LUA_REGISTRYINDEX, COUNTS_DEPTH.as_ptr())
            != ffi::LUA_TNIL;
        ffi::lua_settop(state, args);
        if counts || args < 1 {
            return every_case(state, EVERY_ENCODE);
        }
        // Nothing in here raises a Lua error (see `write_json`), and a panic
        // must not travel through Lua's frames.
        let written = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            DOCUMENT.with(|out| {
                let out = &mut *out.borrow_mut();
                out.clear();
                write_json(state, 1, out, 0).then_some((out.as_ptr(), out.len()))
            })
        }))
        .unwrap_or(None);
        let Some((start, len)) = written else {
            let_go_of_long();
            ffi::lua_settop(state, args);
            return every_case(state, EVERY_ENCODE);
        };
        // Lua copies it before it does anything that could run another
        // script function, and with it this one, again.
        ffi::lua_pushlstring(state, start.cast(), len);
        let_go_of_long();
    }
    1
}

/// Keep no more room for the next document than [`KEPT_DOCUMENT`].
fn let_go_of_long() {
    if DOCUMENT.with_borrow(Vec::capacity) > KEPT_DOCUMENT {
        DOCUMENT.set(Vec::new());
    }
}

/// Write the value at `idx` of Lua's stack as `lua::lua_to_json_value` and
/// serde_json write it. False, with what was written to be thrown away, for
/// anything but: nil, booleans, finite numbers, UTF-8 strings, and tables of
/// those with no metatable whose keys are all strings, or 1 to n, no deeper
/// than [`DEPTH_MAX`].
///
/// Raises no Lua error: lookups are raw, `lua_next` is given only the keys
/// it returned, and `lua_tolstring` converts nothing, being asked for
/// strings alone.
unsafe fn write_json(
    state: *mut ffi::lua_State,
    idx: c_int,
    out: &mut Vec<u8>,
    depth: u32,
) -> bool {
    unsafe {
        match ffi::lua_type(state, idx) {
            ffi::LUA_TNIL => out.extend_from_slice(b"null"),
            ffi::LUA_TBOOLEAN => out.extend_from_slice(if ffi::lua_toboolean(state, idx) != 0 {
                b"true"
            } else {
                b"false"
            }),
            ffi::LUA_TNUMBER if ffi::lua_isinteger(state, idx) != 0 => {
                write_integer(out, ffi::lua_tointeger(state, idx));
            }
            ffi::LUA_TNUMBER => {
                let n = ffi::lua_tonumber(state, idx);
                // 14 significant digits hold it, so it is written whole.
                if n.trunc() == n && n.abs() < 1e14 {
                    write_integer(out, n as i64);
                } else {
                    return false;
                }
            }
            ffi::LUA_TSTRING => return write_string(state, idx, out),
            ffi::LUA_TTABLE => return write_table(state, idx, out, depth),
            _ => return false,
        }
    }
    true
}

fn write_integer(out: &mut Vec<u8>, n: i64) {
    if n < 0 {
        out.push(b'-');
    }
    crate::resp::write::push_decimal(out, n.unsigned_abs());
}

/// [`write_json`] of the string at `idx`.
unsafe fn write_string(state: *mut ffi::lua_State, idx: c_int, out: &mut Vec<u8>) -> bool {
    let text = unsafe {
        let mut len = 0usize;
        let start = ffi::lua_tolstring(state, idx, &mut len);
        // SAFETY: Lua keeps the bytes of a string that is on its stack.
        std::slice::from_raw_parts(start.cast::<u8>(), len)
    };
    // Nothing to escape, nearly always.
    if text
        .iter()
        .all(|b| matches!(b, 0x20..=0x7e) && !matches!(b, b'"' | b'\\'))
    {
        out.push(b'"');
        out.extend_from_slice(text);
        out.push(b'"');
        return true;
    }
    std::str::from_utf8(text).is_ok_and(|text| serde_json::to_writer(out, text).is_ok())
}

/// [`write_json`] of the table at `idx`.
unsafe fn write_table(
    state: *mut ffi::lua_State,
    idx: c_int,
    out: &mut Vec<u8>,
    depth: u32,
) -> bool {
    unsafe {
        if depth >= DEPTH_MAX || ffi::lua_checkstack(state, 4) == 0 {
            return false;
        }
        if ffi::lua_getmetatable(state, idx) != 0 {
            return false;
        }
        // An array has its keys counted; anything else is written as it is
        // walked, once.
        ffi::lua_pushnil(state);
        if ffi::lua_next(state, idx) == 0 {
            out.extend_from_slice(b"{}");
            return true;
        }
        if ffi::lua_type(state, -2) != ffi::LUA_TSTRING {
            let mut entries: ffi::lua_Integer = 0;
            loop {
                ffi::lua_pop(state, 1);
                if ffi::lua_isinteger(state, -1) == 0 || ffi::lua_tointeger(state, -1) < 1 {
                    return false;
                }
                entries += 1;
                if ffi::lua_next(state, idx) == 0 {
                    break;
                }
            }
            out.push(b'[');
            for at in 1..=entries {
                if at > 1 {
                    out.push(b',');
                }
                // As many keys as the highest of them, or there is a gap.
                if ffi::lua_rawgeti(state, idx, at) == ffi::LUA_TNIL {
                    return false;
                }
                let value = ffi::lua_gettop(state);
                if !write_json(state, value, out, depth + 1) {
                    return false;
                }
                ffi::lua_pop(state, 1);
            }
            out.push(b']');
            return true;
        }
        out.push(b'{');
        loop {
            let value = ffi::lua_gettop(state);
            if ffi::lua_type(state, value - 1) != ffi::LUA_TSTRING
                || !write_string(state, value - 1, out)
            {
                return false;
            }
            out.push(b':');
            if !write_json(state, value, out, depth + 1) {
                return false;
            }
            ffi::lua_pop(state, 1);
            if ffi::lua_next(state, idx) == 0 {
                break;
            }
            out.push(b',');
        }
        out.push(b'}');
        true
    }
}

unsafe extern "C-unwind" fn cmsgpack_unpack(state: *mut ffi::lua_State) -> c_int {
    unsafe {
        let args = ffi::lua_gettop(state);
        if args >= 1 && ffi::lua_type(state, 1) == ffi::LUA_TSTRING {
            let mut len = 0usize;
            let start = ffi::lua_tolstring(state, 1, &mut len);
            // SAFETY: the string stays at the bottom of the stack, and Lua
            // keeps its bytes while it does.
            let bytes = std::slice::from_raw_parts(start.cast::<u8>(), len);
            if push_msgpack(state, bytes, 0, 0).is_some() {
                return 1;
            }
            ffi::lua_settop(state, args);
        }
        every_case(state, EVERY_UNPACK)
    }
}

/// Put the MessagePack value of `buf` at `pos` on Lua's stack, as
/// `lua::msgpack_decode` makes it: where the next begins. `None`, with
/// whatever was pushed on the way left for the caller to remove, for what is
/// cut short, of an unknown type, or nested deeper than [`DEPTH_MAX`], and
/// for a map with a key that is not a string or an integer.
///
/// Holds nothing that needs dropping: Lua may raise an error here, when it
/// is out of memory.
unsafe fn push_msgpack(
    state: *mut ffi::lua_State,
    buf: &[u8],
    pos: usize,
    depth: u32,
) -> Option<usize> {
    /// The `N` bytes at `at`.
    fn bytes<const N: usize>(buf: &[u8], at: usize) -> Option<[u8; N]> {
        buf.get(at..at.checked_add(N)?)?.try_into().ok()
    }
    let kind = *buf.get(pos)?;
    let at = pos + 1;
    let integer = |n: i64, end: usize| {
        unsafe { ffi::lua_pushinteger(state, n) };
        Some(end)
    };
    let string = |len: usize, at: usize| {
        let text = buf.get(at..at.checked_add(len)?)?;
        unsafe { ffi::lua_pushlstring(state, text.as_ptr().cast(), len) };
        Some(at + len)
    };
    let array = |n: usize, at| unsafe { push_msgpack_table(state, buf, at, n, false, depth) };
    let map = |n: usize, at| unsafe { push_msgpack_table(state, buf, at, n, true, depth) };
    match kind {
        0x00..=0x7f => integer(i64::from(kind), at),
        0x80..=0x8f => map(usize::from(kind & 0x0f), at),
        0x90..=0x9f => array(usize::from(kind & 0x0f), at),
        0xa0..=0xbf => string(usize::from(kind & 0x1f), at),
        0xc0 => {
            unsafe { ffi::lua_pushnil(state) };
            Some(at)
        }
        0xc2 | 0xc3 => {
            unsafe { ffi::lua_pushboolean(state, c_int::from(kind == 0xc3)) };
            Some(at)
        }
        0xca => {
            let n = f32::from_be_bytes(bytes(buf, at)?);
            unsafe { ffi::lua_pushnumber(state, f64::from(n)) };
            Some(at + 4)
        }
        0xcb => {
            let n = f64::from_be_bytes(bytes(buf, at)?);
            unsafe { ffi::lua_pushnumber(state, n) };
            Some(at + 8)
        }
        0xcc => integer(i64::from(*buf.get(at)?), at + 1),
        0xcd => integer(i64::from(u16::from_be_bytes(bytes(buf, at)?)), at + 2),
        0xce => integer(i64::from(u32::from_be_bytes(bytes(buf, at)?)), at + 4),
        0xcf => integer(u64::from_be_bytes(bytes(buf, at)?) as i64, at + 8),
        0xd0 => integer(i64::from(i8::from_be_bytes(bytes(buf, at)?)), at + 1),
        0xd1 => integer(i64::from(i16::from_be_bytes(bytes(buf, at)?)), at + 2),
        0xd2 => integer(i64::from(i32::from_be_bytes(bytes(buf, at)?)), at + 4),
        0xd3 => integer(i64::from_be_bytes(bytes(buf, at)?), at + 8),
        0xd9 => string(usize::from(*buf.get(at)?), at + 1),
        0xda => string(usize::from(u16::from_be_bytes(bytes(buf, at)?)), at + 2),
        0xdb => string(u32::from_be_bytes(bytes(buf, at)?) as usize, at + 4),
        0xdc => array(usize::from(u16::from_be_bytes(bytes(buf, at)?)), at + 2),
        0xdd => array(u32::from_be_bytes(bytes(buf, at)?) as usize, at + 4),
        0xde => map(usize::from(u16::from_be_bytes(bytes(buf, at)?)), at + 2),
        0xdf => map(u32::from_be_bytes(bytes(buf, at)?) as usize, at + 4),
        0xe0..=0xff => integer(i64::from(kind as i8), at),
        _ => None,
    }
}

/// [`push_msgpack`] of an array, or a map, of `count` entries.
unsafe fn push_msgpack_table(
    state: *mut ffi::lua_State,
    buf: &[u8],
    mut pos: usize,
    count: usize,
    map: bool,
    depth: u32,
) -> Option<usize> {
    unsafe {
        // An entry takes a byte at least: a count past that is cut short.
        if depth >= DEPTH_MAX
            || count > buf.len().saturating_sub(pos)
            || ffi::lua_checkstack(state, 4) == 0
        {
            return None;
        }
        // Empty, with no room for the entries: how a table grew decides what
        // `#` says of one with holes, and the count is only what the data
        // says.
        ffi::lua_createtable(state, 0, 0);
        for at in 1..=count {
            if map {
                pos = push_msgpack(state, buf, pos, depth + 1)?;
                if ffi::lua_type(state, -1) != ffi::LUA_TSTRING
                    && ffi::lua_isinteger(state, -1) == 0
                {
                    return None;
                }
            }
            pos = push_msgpack(state, buf, pos, depth + 1)?;
            if map {
                ffi::lua_rawset(state, -3);
            } else {
                ffi::lua_rawseti(state, -2, at as ffi::lua_Integer);
            }
        }
        Some(pos)
    }
}

#[cfg(test)]
mod tests {
    use super::super::lua::codec_test_vm;
    use mlua::prelude::*;

    /// What `script` returns or raises.
    fn run(lua: &Lua, script: &str) -> Result<String, String> {
        lua.load(script)
            .eval::<LuaString>()
            .map(|s| s.as_bytes().iter().map(|b| format!("{b:02x}")).collect())
            .map_err(|e| e.to_string().lines().next().unwrap_or("").to_string())
    }

    /// `cjson.encode` writes what the function that knows every case writes,
    /// and raises what it raises.
    #[test]
    fn encode_writes_what_the_whole_one_writes() {
        let (lua, every_encode, _) = codec_test_vm();
        lua.globals().raw_set("every", every_encode).unwrap();
        for value in [
            "nil",
            "true",
            "false",
            "0",
            "-1",
            "1/3",
            "-0.0",
            "10/2",
            "1e13",
            "1e14",
            "1e15",
            "123456789012345",
            "123456789012345.0",
            "99999999999999.0",
            "0/0",
            "1/0",
            "math.mininteger",
            "math.maxinteger",
            "2^53",
            "1734567890123.0",
            "'plain'",
            "''",
            "'q\"b\\\\s/ \\n\\r\\t\\b\\f\\0\\31\\127'",
            "'\\195\\169\\226\\130\\172 \\240\\159\\152\\128'",
            "'\\255\\254'",
            "{}",
            "{{}}",
            "{1,2,3}",
            "{1,2,nil,4}",
            "{1,nil}",
            "{[1]=1,[3]=3}",
            "{[2]=2}",
            "{[0]=1}",
            "{[-1]=1}",
            "{[1.5]=1}",
            "{[true]=1}",
            "{a={[true]=1}}",
            "{1,2,a=3}",
            "{a=1}",
            "{a=1,[1]=2}",
            "{['1']=1,[1]=2}",
            "{['\\255']=1,['\\254']=2}",
            "{a={b={c={1,{d='e'}}}},f='g',h=false,i=1.5,j=-7}",
            "{attempts=0,removeOnComplete=true,delay=0,timestamp=1734567890123,kl=20}",
            "tostring",
            "{f=tostring}",
            "setmetatable({1},{__index={2}})",
            "setmetatable({},{__index=function() return nil end})",
            "{x=setmetatable({a=1},{})}",
            "(function() local t={} for i=1,40 do t={t} end return t end)()",
            "(function() local t={} for i=1,31 do t={a=t} end return t end)()",
            "(function() local t={} for i=1,100 do t={t} end return t end)()",
            "(function() local t={} for i=1,3000 do t[i]=tostring(i) end return t end)()",
            "('x'):rep(200000)",
        ] {
            // One table, given to both: another could have its keys in
            // another order. In a table of its own, as it may be nil.
            let made: LuaTable = lua.load(format!("return {{v = {value}}}")).eval().unwrap();
            lua.globals().raw_set("given", made).unwrap();
            let fast = run(&lua, "return cjson.encode(given.v)");
            let whole = run(&lua, "return every(given.v)");
            assert_eq!(fast.is_err(), whole.is_err(), "{value}");
            assert_eq!(fast, whole, "{value}");
        }
        // Without an argument, and with more than one.
        assert_eq!(
            run(&lua, "return cjson.encode()"),
            run(&lua, "return every()")
        );
        assert_eq!(
            run(&lua, "return cjson.encode({1}, 2)"),
            run(&lua, "return every({1}, 2)")
        );
        // A lower limit on nesting is kept to.
        assert!(
            run(
                &lua,
                "cjson.encode_max_depth(2) return cjson.encode({{{1}}})"
            )
            .is_err()
        );
        assert!(run(&lua, "return cjson.encode({{1}})").is_ok());
        assert!(
            run(
                &lua,
                "cjson.encode_max_depth(1000) return cjson.encode({{{1}}})"
            )
            .is_ok()
        );
    }

    /// Tables one in the other that each say they hold as many entries as
    /// there are bytes: refused, without room made for what is not there.
    #[test]
    fn unpack_makes_no_room_for_entries_that_are_not_there() {
        const BYTES: usize = 10_000_000;
        for (kind, key) in [(0xdd, &[][..]), (0xdf, &[0xa1, b'k'][..])] {
            let (lua, _, _) = codec_test_vm();
            let mut data = Vec::new();
            for _ in 0..31 {
                data.push(kind);
                data.extend_from_slice(&(BYTES as u32 - 1000).to_be_bytes());
                data.extend_from_slice(key);
            }
            // One entry that takes the rest.
            data.push(0xdb);
            data.extend_from_slice(&(BYTES as u32).to_be_bytes());
            data.resize(data.len() + BYTES, b'x');
            let data = lua.create_string(&data).unwrap();
            lua.globals().raw_set("data", data).unwrap();
            // Room for that string twice, and little more: past it, the
            // error would say so.
            lua.set_memory_limit(lua.used_memory() + 2 * BYTES + 4_000_000)
                .unwrap();
            let refused = run(&lua, "return cmsgpack.unpack(data)").unwrap_err();
            assert!(refused.contains("msgpack:"), "{refused}");
        }
    }

    /// A long document's buffer is not kept.
    #[test]
    fn encode_keeps_no_long_buffer() {
        let (lua, _, _) = codec_test_vm();
        let kept = || super::DOCUMENT.with_borrow(Vec::capacity);
        run(&lua, "return cjson.encode(('x'):rep(1000000))").unwrap();
        assert!(kept() <= super::KEPT_DOCUMENT);
        // Nor one that was left half written.
        run(&lua, "return cjson.encode({('x'):rep(1000000), 1/3})").unwrap();
        assert!(kept() <= super::KEPT_DOCUMENT);
        run(&lua, "return cjson.encode({1})").unwrap();
        assert!(kept() > 0);
    }

    /// `keys` in every order.
    fn orders(keys: &[u8]) -> Vec<Vec<u8>> {
        if keys.is_empty() {
            return vec![Vec::new()];
        }
        let mut all = Vec::new();
        for at in 0..keys.len() {
            let mut rest = keys.to_vec();
            let first = rest.remove(at);
            for mut order in orders(&rest) {
                order.insert(0, first);
                all.push(order);
            }
        }
        all
    }

    /// `cmsgpack.unpack` makes what the function that knows every case makes,
    /// of every value whole, cut at every byte, and with any byte changed.
    #[test]
    fn unpack_makes_what_the_whole_one_makes() {
        let (lua, _, every_unpack) = codec_test_vm();
        lua.globals().raw_set("every", every_unpack).unwrap();
        // A value written out: the length Lua gives each table, and its keys
        // in order.
        let checks: LuaTable = lua
            .load(
            "local show function show(v) if type(v) ~= 'table' then return math.type(v) or type(v), tostring(v) end \
             local keys = {} for k in pairs(v) do keys[#keys + 1] = k end \
             table.sort(keys, function(a, b) return tostring(a) .. type(a) < tostring(b) .. type(b) end) \
             local out = {} for _, k in ipairs(keys) do \
             out[#out + 1] = table.concat({(math.type(k) or type(k)), (type(k) == 'table' and show(k) or tostring(k)), '=', show(v[k])}, ' ') end \
             return '{#' .. #v .. ';' .. table.concat(out, ';') .. '}' end \
             local function both(s) local a, x = pcall(function() return table.concat({show(cmsgpack.unpack(s))}, ' ') end) \
             local b, y = pcall(function() return table.concat({show(every(s))}, ' ') end) \
             if type(x) == 'table' then x = x.err end if type(y) == 'table' then y = y.err end \
             if a ~= b or (a and x ~= y) then return 'differ: ' .. tostring(x) .. ' / ' .. tostring(y) end \
             return 'same' end \
             return {both = both, show = show}",
        )
        .eval()
        .unwrap();
        let both: LuaFunction = checks.get("both").unwrap();
        lua.globals()
            .raw_set("show", checks.get::<LuaFunction>("show").unwrap())
            .unwrap();
        let same = |bytes: &[u8]| {
            let got: String = both.call(lua.create_string(bytes).unwrap()).unwrap();
            assert_eq!(got, "same", "{bytes:02x?}");
        };
        let mut values: Vec<Vec<u8>> = vec![
            vec![],
            vec![0xc1],
            vec![0xc0],
            vec![0xcc, 200],
            vec![0xcd, 1, 2],
            vec![0xce, 255, 2, 3, 4],
            vec![0xcf, 255, 255, 255, 255, 255, 255, 255, 255],
            vec![0xd0, 0x80],
            vec![0xd1, 0x80, 1],
            vec![0xd2, 0x80, 1, 2, 3],
            vec![0xd3, 0x80, 1, 2, 3, 4, 5, 6, 7],
            vec![0xca, 0x3f, 0x80, 0, 0],
            vec![0xcb, 0x42, 0x79, 0x3d, 0xb5, 0x5b, 0xc0, 0xb0, 0],
            vec![0xe0, 1, 2],
            // Maps with keys of nil, NaN, a float, a table, and the same twice.
            vec![0x82, 0xc0, 1, 0xa1, b'a', 2],
            vec![0x81, 0xcb, 0x7f, 0xf8, 0, 0, 0, 0, 0, 0, 1],
            vec![0x81, 0xca, 0x40, 0, 0, 0, 7],
            vec![0x81, 0x91, 1, 7],
            vec![0x82, 0xa1, b'a', 1, 0xa1, b'a', 2],
            vec![0x82, 1, 0xc0, 2, 0xc3],
            vec![0x93, 1, 0xc0, 3],
            vec![0xdd, 0xff, 0xff, 0xff, 0xff, 1],
            vec![0xdf, 0xff, 0xff, 0xff, 0xff, 1, 1],
            vec![0xdb, 0xff, 0xff, 0xff, 0xff, 1],
            vec![0x91; 31],
            [vec![0x91; 40], vec![1]].concat(),
            vec![0x91; 300],
            [vec![0xda, 1, 0], vec![b'z'; 256]].concat(),
            [vec![0xd9, 3], b"abc".to_vec()].concat(),
            [vec![0xdc, 0, 2, 1, 2], vec![9]].concat(),
            [vec![0xde, 0, 1, 0xa1, b'k', 0xc2], vec![9]].concat(),
        ];
        // Nil at the start, in the middle and at the end, in arrays of every
        // length up to 20; what `#` says of those depends on how the table
        // was made.
        for len in 1..=20u8 {
            for nil in 0..len {
                let array = |ends: &[u8]| {
                    let mut array = vec![0xdc, 0, len];
                    array.extend((0..len).map(|i| if ends.contains(&i) { 0xc0 } else { i }));
                    array
                };
                same(&array(&[nil]));
                same(&array(&[nil, len - 1]));
                same(&array(&[0, nil]));
                same(&[vec![0x91], array(&[nil])].concat());
            }
        }
        // Maps whose keys are integers, in many orders, with and without holes
        // and nil.
        for keys in [
            &[1, 2, 3, 4, 5][..],
            &[1, 2, 4, 8, 16],
            &[2, 3, 4],
            &[1, 2, 3, 5, 6, 7],
        ] {
            for order in orders(keys) {
                let mut map = vec![0x80 | order.len() as u8];
                let mut holed = map.clone();
                for (i, key) in order.iter().enumerate() {
                    map.extend([*key, 7]);
                    holed.extend([*key, if i % 3 == 1 { 0xc0 } else { 7 }]);
                }
                same(&map);
                same(&holed);
            }
        }
        // What BullMQ sends with a job.
        let mut job = vec![0x99, 0xd9, 10];
        job.extend_from_slice(b"bull:{q0}:");
        job.extend_from_slice(&[0xa0, 0xa1, b'j', 0xcb, 0x42, 0x79, 0x3d, 0xb5, 0x5b, 0xc0]);
        job.extend_from_slice(&[0xb0, 0, 0xc0, 0xc0, 0xc0, 0xc0, 0xc0]);
        job.extend_from_slice(&[0xde, 0, 2, 0xa8]);
        job.extend_from_slice(b"attempts");
        job.extend_from_slice(&[0, 0xb0]);
        job.extend_from_slice(b"removeOnComplete");
        job.push(0xc3);
        values.push(job);
        for value in &values {
            same(value);
            for end in 0..value.len().min(80) {
                same(&value[..end]);
            }
            for at in 0..value.len().min(60) {
                for byte in (0..=255).step_by(7) {
                    let mut changed = value.clone();
                    changed[at] = byte;
                    same(&changed);
                }
            }
        }
        // What is not a string: a number is one to `cmsgpack.unpack`.
        for script in [
            "cmsgpack.unpack(12)",
            "cmsgpack.unpack()",
            "cmsgpack.unpack({})",
        ] {
            let whole = script.replace("cmsgpack.unpack", "every");
            let show = |s: &str| {
                lua.load(format!("return (show({s}))"))
                    .eval::<String>()
                    .map_err(|_| ())
            };
            assert_eq!(show(script), show(&whole), "{script}");
        }
    }
}
