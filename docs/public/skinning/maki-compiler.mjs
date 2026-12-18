// SPDX-License-Identifier: GPL-3.0-or-later

// Browser-side MAKI (.m -> .maki) compiler.
// Emits standard Winamp 5 / Wasabi MAKI bytecode ("FG" header, version 23)
// so scripts run live in walkit.wasm AND export into Winamp 5-compatible .wal files.

const PRIMITIVES = {
  int: 2,
  float: 3,
  double: 4,
  boolean: 5,
  bool: 5,
  string: 6,
};

// Core Wasabi classes & GUIDs (lowercase hex without dashes, matching std.mi)
const CLASSES = {
  object: { guid: "516549710d874a5191e3a6b53235f3e7", parent: null },
  system: { guid: "d6f50f6493fa49b793f1ba66efae3e98", parent: "object" },
  container: { guid: "e90dc47b840d4ae7b02c040bd275f7fc", parent: "object" },
  wac: { guid: "00c074a0fea249a0be8dfabbdb161640", parent: "object" },
  list: { guid: "b2023ab5434d4ba1beae59637503f3c6", parent: "object" },
  bitlist: { guid: "87c65778e74349fe85f909cc532afd56", parent: "object" },
  map: { guid: "38603665461b42a7aa75d83f6667bf73", parent: "object" },
  popupmenu: { guid: "f4787af4b2bb4ef79cfbe74ba9bea88d", parent: "object" },
  region: { guid: "3a370c023cbf439f84f186885bcf1e36", parent: "object" },
  timer: { guid: "5d0c5bb67de14b1fa70f8d1659941941", parent: "object" },
  guiobject: { guid: "4ee3e199c6364bec97cd78bc9c8628b0", parent: "object" },
  group: { guid: "45be95e520724191935cbb5ff9f117fd", parent: "guiobject" },
  layout: { guid: "60906d4e537e482eb004cc9461885672", parent: "group" },
  windowholder: { guid: "403abcc06f224bd68ba410c829932547", parent: "guiobject" },
  componentbucket: { guid: "97aa3e4df4d04fa8817b0af22a454983", parent: "guiobject" },
  edit: { guid: "64e4bbfa81f449d9b0c0a85b2ec3bcfd", parent: "guiobject" },
  slider: { guid: "62b65e3f375e408d8dea76814ab91b77", parent: "guiobject" },
  vis: { guid: "ce4f97be77b04e199956d49833c96c27", parent: "guiobject" },
  eqvis: { guid: "8d1eba38489e483eb9608d1f43c5c405", parent: "guiobject" },
  status: { guid: "0f08c940af394b2380f3b8c48f7ebb59", parent: "guiobject" },
  text: { guid: "efaa8672310e41fab7dc85a9525bcb4b", parent: "guiobject" },
  title: { guid: "7dfd324437514e7cbf4082ae5f3adc33", parent: "guiobject" },
  layer: { guid: "5ab9fa159a7d4557abc86557a6c67ca9", parent: "guiobject" },
  button: { guid: "698eddcd8f1e4fec9b12f944f909ff45", parent: "guiobject" },
  animatedlayer: { guid: "6b64cd275a264c4b8c59e6a70cf6493a", parent: "layer" },
  albumartlayer: { guid: "6dcb05e48ac448c2b19349f0910ef54a", parent: "layer" },
  togglebutton: { guid: "b4dccfff81fe4bcc961b720fd5be0fff", parent: "button" },
  nstatesbutton: { guid: "b4dccfff81fe4bcc961b720fd5be0fff", parent: "button" },
  dropdownlist: { guid: "36d59b7103fd4af897950502b7db267a", parent: "guiobject" },
  tabsheet: { guid: "b5baa53505b34dcbadc1e618d28f6896", parent: "guiobject" },
  frame: { guid: "e2bbc14d84f64173bdb3b2eb2f665550", parent: "guiobject" },
  menu: { guid: "73c00594961f401b9b1b672427ac4165", parent: "guiobject" },
  pledit: { guid: "345beebc0229492190be6cb6a49a79d9", parent: "object" },
  config: { guid: "593dba22d0774976b952f4713655400b", parent: "object" },
  configitem: { guid: "d40302823aab4d87878d12326fadfcd5", parent: "object" },
  configattribute: { guid: "24dec283b76e4a368ccc9e24c46b6c73", parent: "object" },
};

const OP = {
  PUSH: 0x01,
  POP: 0x02,
  POP_TO: 0x03,
  EQ: 0x08,
  NE: 0x09,
  GT: 0x0a,
  GE: 0x0b,
  LT: 0x0c,
  LE: 0x0d,
  JUMP_IF_NOT: 0x10,
  JUMP_IF: 0x11,
  JUMP: 0x12,
  CALL: 0x18,
  CALL_GLOBAL: 0x19,
  RETURN: 0x21,
  COMPLETE: 0x28,
  MOV: 0x30,
  POST_INC: 0x38,
  POST_DEC: 0x39,
  PRE_INC: 0x3a,
  PRE_DEC: 0x3b,
  ADD: 0x40,
  SUB: 0x41,
  MUL: 0x42,
  DIV: 0x43,
  MOD: 0x44,
  AND: 0x48,
  OR: 0x49,
  NOT: 0x4a,
  BIT_NOT: 0x4b,
  NEG: 0x4c,
  XOR: 0x4d,
  LOG_AND: 0x50,
  LOG_OR: 0x51,
  SHL: 0x58,
  SHR: 0x59,
  NEW: 0x60,
  DELETE: 0x61,
};

function tokenize(src) {
  const tokens = [];
  let i = 0;
  let line = 1;
  while (i < src.length) {
    const ch = src[i];
    if (ch === "\n") {
      line++;
      i++;
      continue;
    }
    if (/\s/.test(ch)) {
      i++;
      continue;
    }
    // Preprocessor lines (#include, #define ignored)
    if (ch === "#") {
      while (i < src.length && src[i] !== "\n") i++;
      continue;
    }
    // Line comment
    if (ch === "/" && src[i + 1] === "/") {
      while (i < src.length && src[i] !== "\n") i++;
      continue;
    }
    // Block comment
    if (ch === "/" && src[i + 1] === "*") {
      i += 2;
      while (i < src.length && !(src[i] === "*" && src[i + 1] === "/")) {
        if (src[i] === "\n") line++;
        i++;
      }
      i += 2;
      continue;
    }
    // String literal
    if (ch === '"') {
      let s = "";
      i++;
      while (i < src.length && src[i] !== '"') {
        if (src[i] === "\\") {
          i++;
          const esc = src[i];
          if (esc === "n") s += "\n";
          else if (esc === "t") s += "\t";
          else if (esc === "r") s += "\r";
          else s += esc;
        } else {
          if (src[i] === "\n") line++;
          s += src[i];
        }
        i++;
      }
      if (src[i] !== '"') throw new Error(`Line ${line}: Unterminated string`);
      i++;
      tokens.push({ type: "str", val: s, line });
      continue;
    }
    // Number
    if (/[0-9]/.test(ch) || (ch === "." && /[0-9]/.test(src[i + 1] || ""))) {
      let num = "";
      let isFloat = false;
      if (ch === "0" && (src[i + 1] === "x" || src[i + 1] === "X")) {
        num = "0x";
        i += 2;
        while (i < src.length && /[0-9a-fA-F]/.test(src[i])) num += src[i++];
        tokens.push({ type: "int", val: parseInt(num, 16) | 0, line });
        continue;
      }
      while (i < src.length && /[0-9.]/.test(src[i])) {
        if (src[i] === ".") isFloat = true;
        num += src[i++];
      }
      tokens.push({ type: isFloat ? "float" : "int", val: isFloat ? parseFloat(num) : parseInt(num, 10) | 0, line });
      continue;
    }
    // Identifier / keyword
    if (/[a-zA-Z_]/.test(ch)) {
      let id = "";
      while (i < src.length && /[a-zA-Z0-9_]/.test(src[i])) id += src[i++];
      tokens.push({ type: "id", val: id, line });
      continue;
    }
    // Multi-char operators
    const two = src.slice(i, i + 2);
    if (["==", "!=", "<=", ">=", "&&", "||", "++", "--", "+=", "-=", "*=", "/=", "<<", ">>"].includes(two)) {
      tokens.push({ type: "op", val: two, line });
      i += 2;
      continue;
    }
    if ("+-*/%&|^!~<>(){}[];,.:=".includes(ch)) {
      tokens.push({ type: "op", val: ch, line });
      i++;
      continue;
    }
    throw new Error(`Line ${line}: Unexpected character '${ch}'`);
  }
  tokens.push({ type: "eof", val: "", line });
  return tokens;
}

function isTypeToken(tok) {
  if (!tok || tok.type !== "id") return false;
  const lc = tok.val.toLowerCase();
  return lc in PRIMITIVES || lc in CLASSES || lc === "void";
}

export function compileMaki(source) {
  const tokens = tokenize(source);
  let pos = 0;
  const peek = (off = 0) => tokens[Math.min(pos + off, tokens.length - 1)];
  const next = () => tokens[pos++];
  const expect = (type, val) => {
    const t = next();
    if (t.type !== type || (val !== undefined && t.val !== val)) {
      throw new Error(`Line ${t.line}: Expected ${val ?? type}, got '${t.val}'`);
    }
    return t;
  };
  const match = (type, val) => {
    const t = peek();
    if (t.type === type && (val === undefined || t.val === val)) {
      pos++;
      return true;
    }
    return false;
  };

  // Tables for .maki output
  const classList = [];
  const classIndexMap = new Map(); // lowerName -> index
  const ensureClass = (name) => {
    const lc = name.toLowerCase();
    if (!(lc in CLASSES)) throw new Error(`Unknown MAKI class '${name}'`);
    if (classIndexMap.has(lc)) return classIndexMap.get(lc);
    const idx = classList.length;
    if (idx > 0xff) throw new Error("MAKI supports at most 256 imported classes");
    classList.push({ name: lc, guid: CLASSES[lc].guid });
    classIndexMap.set(lc, idx);
    return idx;
  };

  const methodList = [];
  const methodIndexMap = new Map(); // `${classIdx}:${lowerMethod}` -> index
  const ensureMethod = (className, methodName) => {
    const cIdx = ensureClass(className);
    const mLc = methodName.toLowerCase();
    const key = `${cIdx}:${mLc}`;
    if (methodIndexMap.has(key)) return methodIndexMap.get(key);
    const idx = methodList.length;
    methodList.push({ classIndex: cIdx, name: mLc });
    methodIndexMap.set(key, idx);
    return idx;
  };

  const varList = [];
  const constants = []; // { varIndex, value }
  const globals = new Map(); // lowerName -> varInfo
  const functions = new Map(); // lowerName -> { params, retType, codeOffset, callFixups: [] }
  const bindings = []; // { varIndex, methodIndex, codeOffset }

  const addVar = ({ typeName, global = false, system = false, initInt = 0, initFloat = null, constantStr = null }) => {
    const lc = typeName.toLowerCase();
    const idx = varList.length;
    if (lc in CLASSES) {
      const cIdx = ensureClass(lc);
      varList.push({ isObject: true, typeOffset: cIdx, u1: 0, u2: 0, global, system });
    } else if (lc in PRIMITIVES) {
      let u1 = 0;
      let u2 = 0;
      if (lc === "int" || lc === "boolean" || lc === "bool") {
        u1 = initInt & 0xffff;
        u2 = (initInt >>> 16) & 0xffff;
      } else if ((lc === "float" || lc === "double") && initFloat !== null) {
        const buf = new ArrayBuffer(4);
        new DataView(buf).setFloat32(0, initFloat, true);
        const bits = new DataView(buf).getUint32(0, true);
        u1 = bits & 0xffff;
        u2 = (bits >>> 16) & 0xffff;
      }
      varList.push({ isObject: false, typeOffset: PRIMITIVES[lc], u1, u2, global, system });
      if (constantStr !== null) constants.push({ varIndex: idx, value: constantStr });
    } else {
      throw new Error(`Unknown type '${typeName}'`);
    }
    return idx;
  };

  // Predeclare System as var 0
  const sysIdx = addVar({ typeName: "System", global: true, system: true });
  globals.set("system", { index: sysIdx, type: "system" });

  // Bytecode buffer
  const code = [];
  const emitU8 = (b) => { code.push(b & 0xff); };
  const emitI32 = (v) => {
    code.push(v & 0xff, (v >> 8) & 0xff, (v >> 16) & 0xff, (v >> 24) & 0xff);
  };
  const emitOp = (opcode) => {
    const off = code.length;
    emitU8(opcode);
    return off;
  };
  const emitOpIdx = (opcode, idx) => {
    const off = code.length;
    emitU8(opcode);
    emitI32(idx);
    return off;
  };
  const emitJump = (opcode) => {
    const off = code.length;
    emitU8(opcode);
    emitI32(0);
    return off;
  };
  const patchJump = (jumpOff, targetOff = code.length) => {
    const rel = targetOff - 5 - jumpOff;
    code[jumpOff + 1] = rel & 0xff;
    code[jumpOff + 2] = (rel >> 8) & 0xff;
    code[jumpOff + 3] = (rel >> 16) & 0xff;
    code[jumpOff + 4] = (rel >> 24) & 0xff;
  };

  const intConstCache = new Map();
  const strConstCache = new Map();
  const floatConstCache = new Map();

  const constInt = (val) => {
    const v = val | 0;
    if (intConstCache.has(v)) return intConstCache.get(v);
    const idx = addVar({ typeName: "int", initInt: v });
    intConstCache.set(v, idx);
    return idx;
  };
  const constFloat = (val) => {
    if (floatConstCache.has(val)) return floatConstCache.get(val);
    const idx = addVar({ typeName: "float", initFloat: val });
    floatConstCache.set(val, idx);
    return idx;
  };
  const constStr = (val) => {
    if (strConstCache.has(val)) return strConstCache.get(val);
    const idx = addVar({ typeName: "string", constantStr: val });
    strConstCache.set(val, idx);
    return idx;
  };

  // Parse top-level declarations & definitions
  const topUnits = [];
  while (peek().type !== "eof") {
    if (peek().type === "id" && peek().val.toLowerCase() === "global") {
      next();
      const typeTok = expect("id");
      while (true) {
        const nameTok = expect("id");
        const lcName = nameTok.val.toLowerCase();
        const vIdx = addVar({ typeName: typeTok.val, global: true });
        globals.set(lcName, { index: vIdx, type: typeTok.val.toLowerCase() });
        if (match("op", "=")) {
          throw new Error(`Line ${nameTok.line}: Global initializers are not supported in MAKI; assign inside System.onScriptLoaded()`);
        }
        if (!match("op", ",")) break;
      }
      expect("op", ";");
      continue;
    }

    if (peek().type === "id" && peek().val.toLowerCase() === "function") {
      next();
      let retType = "void";
      if (isTypeToken(peek()) && peek(1).type === "id" && peek(2).val === "(") {
        retType = next().val.toLowerCase();
      }
      const fnName = expect("id").val;
      const fnLc = fnName.toLowerCase();
      expect("op", "(");
      const params = [];
      if (!match("op", ")")) {
        while (true) {
          const pType = expect("id").val.toLowerCase();
          const pName = expect("id").val.toLowerCase();
          params.push({ type: pType, name: pName });
          if (match("op", ")")) break;
          expect("op", ",");
        }
      }
      if (!functions.has(fnLc)) {
        functions.set(fnLc, { params, retType, codeOffset: -1, callFixups: [] });
      }
      if (match("op", ";")) continue;
      // Function body immediately follows
      const bodyStart = pos;
      // Parse body later
      topUnits.push({ kind: "func", name: fnLc, params, retType, bodyPos: bodyStart });
      // Skip braces
      skipBlock();
      continue;
    }

    // Event handler: obj.onEvent(args) { ... }
    if (peek().type === "id" && peek(1).val === "." && peek(2).type === "id") {
      const objTok = next();
      next(); // .
      const evTok = next();
      expect("op", "(");
      const params = [];
      if (!match("op", ")")) {
        while (true) {
          const pType = expect("id").val.toLowerCase();
          const pName = expect("id").val.toLowerCase();
          params.push({ type: pType, name: pName });
          if (match("op", ")")) break;
          expect("op", ",");
        }
      }
      const bodyPos = pos;
      skipBlock();
      topUnits.push({ kind: "event", objName: objTok.val, evName: evTok.val, params, bodyPos, line: objTok.line });
      continue;
    }

    // Function definition without 'Function' keyword: [retType] name(args) { ... }
    if (peek().type === "id" && (peek(1).val === "(" || (isTypeToken(peek()) && peek(1).type === "id" && peek(2).val === "("))) {
      let retType = "void";
      if (isTypeToken(peek()) && peek(1).type === "id" && peek(2).val === "(") {
        retType = next().val.toLowerCase();
      }
      const fnName = next().val;
      const fnLc = fnName.toLowerCase();
      expect("op", "(");
      const params = [];
      if (!match("op", ")")) {
        while (true) {
          const pType = expect("id").val.toLowerCase();
          const pName = expect("id").val.toLowerCase();
          params.push({ type: pType, name: pName });
          if (match("op", ")")) break;
          expect("op", ",");
        }
      }
      if (!functions.has(fnLc)) {
        functions.set(fnLc, { params, retType, codeOffset: -1, callFixups: [] });
      }
      const bodyPos = pos;
      skipBlock();
      topUnits.push({ kind: "func", name: fnLc, params, retType, bodyPos });
      continue;
    }

    throw new Error(`Line ${peek().line}: Unexpected token '${peek().val}' at top level`);
  }

  function skipBlock() {
    expect("op", "{");
    let depth = 1;
    while (depth > 0) {
      const t = next();
      if (t.type === "eof") throw new Error(`Line ${t.line}: Unclosed '{'`);
      if (t.type === "op" && t.val === "{") depth++;
      else if (t.type === "op" && t.val === "}") depth--;
    }
  }

  // Winamp RETF consumes a value even for bare returns and fallthrough.
  const emitVoidReturn = () => {
    emitOpIdx(OP.PUSH, constInt(0));
    emitOp(OP.RETURN);
  };

  // Compile each unit
  for (const unit of topUnits) {
    const locals = new Map();
    const resolveVar = (name, line) => {
      const lc = name.toLowerCase();
      if (locals.has(lc)) return locals.get(lc);
      if (globals.has(lc)) return globals.get(lc);
      throw new Error(`Line ${line}: Undefined variable '${name}'`);
    };

    const startOffset = code.length;
    if (unit.kind === "event") {
      const objInfo = globals.get(unit.objName.toLowerCase());
      if (!objInfo) throw new Error(`Line ${unit.line}: Undefined object '${unit.objName}'`);
      const mIdx = ensureMethod(objInfo.type, unit.evName);
      bindings.push({ varIndex: objInfo.index, methodIndex: mIdx, codeOffset: startOffset });
    } else {
      const fn = functions.get(unit.name);
      fn.codeOffset = startOffset;
      for (const jOff of fn.callFixups) patchJump(jOff, startOffset);
    }

    // COMPLETE stops native event propagation. Parameter pops need no terminator.
    for (const p of unit.params) {
      const pIdx = addVar({ typeName: p.type });
      locals.set(p.name, { index: pIdx, type: p.type });
      emitOpIdx(OP.POP_TO, pIdx);
    }

    pos = unit.bodyPos;

    const compileBlock = () => {
      expect("op", "{");
      while (!match("op", "}")) {
        compileStmt();
      }
    };

    const compileStmt = () => {
      const t = peek();
      if (t.type === "op" && t.val === "{") {
        compileBlock();
        return;
      }
      if (t.type === "op" && t.val === ";") {
        next();
        return;
      }
      if (t.type === "id" && t.val.toLowerCase() === "if") {
        next();
        expect("op", "(");
        compileExpr();
        expect("op", ")");
        const jFalse = emitJump(OP.JUMP_IF_NOT);
        compileStmt();
        if (peek().type === "id" && peek().val.toLowerCase() === "else") {
          next();
          const jEnd = emitJump(OP.JUMP);
          patchJump(jFalse, code.length);
          compileStmt();
          patchJump(jEnd, code.length);
        } else {
          patchJump(jFalse, code.length);
        }
        return;
      }
      if (t.type === "id" && t.val.toLowerCase() === "while") {
        next();
        const loopStart = code.length;
        expect("op", "(");
        compileExpr();
        expect("op", ")");
        const jExit = emitJump(OP.JUMP_IF_NOT);
        compileStmt();
        const jBack = emitJump(OP.JUMP);
        patchJump(jBack, loopStart);
        patchJump(jExit, code.length);
        return;
      }
      if (t.type === "id" && t.val.toLowerCase() === "for") {
        next();
        expect("op", "(");
        if (!match("op", ";")) {
          compileStmtOrExpr();
          expect("op", ";");
        }
        const condStart = code.length;
        let jExit = -1;
        if (!match("op", ";")) {
          compileExpr();
          expect("op", ";");
          jExit = emitJump(OP.JUMP_IF_NOT);
        }
        const stepPos = pos;
        // Skip step expr to compile body first
        let paren = 0;
        while (!(paren === 0 && peek().type === "op" && peek().val === ")")) {
          const tk = next();
          if (tk.type === "op" && tk.val === "(") paren++;
          else if (tk.type === "op" && tk.val === ")") paren--;
        }
        expect("op", ")");
        compileStmt();
        const afterBody = pos;
        pos = stepPos;
        if (peek().type !== "op" || peek().val !== ")") {
          compileExpr();
          emitOp(OP.POP);
        }
        pos = afterBody;
        const jBack = emitJump(OP.JUMP);
        patchJump(jBack, condStart);
        if (jExit >= 0) patchJump(jExit, code.length);
        return;
      }
      if (t.type === "id" && t.val.toLowerCase() === "return") {
        next();
        if (match("op", ";")) {
          emitVoidReturn();
        } else {
          compileExpr();
          expect("op", ";");
          emitOp(OP.RETURN);
        }
        return;
      }
      if (t.type === "id" && t.val.toLowerCase() === "delete") {
        next();
        compileExpr();
        expect("op", ";");
        emitOp(OP.DELETE);
        return;
      }
      // Local variable declaration: Type name [= expr][, name2 [= expr]];
      if (isTypeToken(t) && peek(1).type === "id") {
        const typeName = next().val.toLowerCase();
        while (true) {
          const nameTok = expect("id");
          const vIdx = addVar({ typeName });
          locals.set(nameTok.val.toLowerCase(), { index: vIdx, type: typeName });
          if (match("op", "=")) {
            emitOpIdx(OP.PUSH, vIdx);
            compileExpr();
            emitOp(OP.MOV);
            emitOp(OP.POP);
          }
          if (!match("op", ",")) break;
        }
        expect("op", ";");
        return;
      }

      compileExpr();
      emitOp(OP.POP);
      expect("op", ";");
    };

    const compileStmtOrExpr = () => {
      if (isTypeToken(peek()) && peek(1).type === "id") {
        const typeName = next().val.toLowerCase();
        const nameTok = expect("id");
        const vIdx = addVar({ typeName });
        locals.set(nameTok.val.toLowerCase(), { index: vIdx, type: typeName });
        if (match("op", "=")) {
          emitOpIdx(OP.PUSH, vIdx);
          compileExpr();
          emitOp(OP.MOV);
          emitOp(OP.POP);
        }
      } else {
        compileExpr();
        emitOp(OP.POP);
      }
    };

    const compileExpr = () => compileAssign();

    const compileAssign = () => {
      compileLogOr();
      const t = peek();
      if (t.type === "op" && ["=", "+=", "-=", "*=", "/="].includes(t.val)) {
        const opStr = next().val;
        if (opStr === "=") {
          compileAssign();
          emitOp(OP.MOV);
        } else {
          // Compound assignment: x += y -> x = x + y (re-evaluate target? Simple: duplicate? MAKI has no DUP, so only simple var supported cleanly)
          // Actually our left side already pushed var slot onto stack; we can't peek it without DUP,
          // so for += we can handle simple identifier in primary or emit ADD after? Wait: let's handle simple var!
          throw new Error(`Line ${t.line}: Use 'x = x ${opStr[0]} ...' instead of '${opStr}'`);
        }
      }
    };

    const compileLogOr = () => {
      compileLogAnd();
      while (match("op", "||")) {
        compileLogAnd();
        emitOp(OP.LOG_OR);
      }
    };
    const compileLogAnd = () => {
      compileBitOr();
      while (match("op", "&&")) {
        compileBitOr();
        emitOp(OP.LOG_AND);
      }
    };
    const compileBitOr = () => {
      compileBitXor();
      while (match("op", "|")) {
        compileBitXor();
        emitOp(OP.OR);
      }
    };
    const compileBitXor = () => {
      compileBitAnd();
      while (match("op", "^")) {
        compileBitAnd();
        emitOp(OP.XOR);
      }
    };
    const compileBitAnd = () => {
      compileEq();
      while (match("op", "&")) {
        compileEq();
        emitOp(OP.AND);
      }
    };
    const compileEq = () => {
      compileRel();
      while (peek().type === "op" && (peek().val === "==" || peek().val === "!=")) {
        const opStr = next().val;
        compileRel();
        emitOp(opStr === "==" ? OP.EQ : OP.NE);
      }
    };
    const compileRel = () => {
      compileShift();
      while (peek().type === "op" && ["<", "<=", ">", ">="].includes(peek().val)) {
        const opStr = next().val;
        compileShift();
        emitOp({ "<": OP.LT, "<=": OP.LE, ">": OP.GT, ">=": OP.GE }[opStr]);
      }
    };
    const compileShift = () => {
      compileAdd();
      while (peek().type === "op" && (peek().val === "<<" || peek().val === ">>")) {
        const opStr = next().val;
        compileAdd();
        emitOp(opStr === "<<" ? OP.SHL : OP.SHR);
      }
    };
    const compileAdd = () => {
      compileMul();
      while (peek().type === "op" && (peek().val === "+" || peek().val === "-")) {
        const opStr = next().val;
        compileMul();
        emitOp(opStr === "+" ? OP.ADD : OP.SUB);
      }
    };
    const compileMul = () => {
      compileUnary();
      while (peek().type === "op" && ["*", "/", "%"].includes(peek().val)) {
        const opStr = next().val;
        compileUnary();
        emitOp({ "*": OP.MUL, "/": OP.DIV, "%": OP.MOD }[opStr]);
      }
    };
    const compileUnary = () => {
      const t = peek();
      if (t.type === "op" && t.val === "!") {
        next();
        compileUnary();
        emitOp(OP.NOT);
        return;
      }
      if (t.type === "op" && t.val === "-") {
        next();
        compileUnary();
        emitOp(OP.NEG);
        return;
      }
      if (t.type === "op" && t.val === "~") {
        next();
        compileUnary();
        emitOp(OP.BIT_NOT);
        return;
      }
      if (t.type === "op" && (t.val === "++" || t.val === "--")) {
        const opStr = next().val;
        compileUnary();
        emitOp(opStr === "++" ? OP.PRE_INC : OP.PRE_DEC);
        return;
      }
      if (t.type === "id" && t.val.toLowerCase() === "new") {
        next();
        const clsTok = expect("id");
        const cIdx = ensureClass(clsTok.val);
        emitOpIdx(OP.NEW, cIdx);
        return;
      }
      compilePostfix();
    };

    const compilePostfix = () => {
      let exprType = compilePrimary();
      while (true) {
        if (match("op", ".")) {
          const mTok = expect("id");
          expect("op", "(");
          const args = [];
          if (!match("op", ")")) {
            while (true) {
              const argPos = pos;
              // We must push args in reverse order! Collect token ranges or compile?
              // Simple: parse arg start/end, or even simpler: most calls have 0-4 args;
              // we can parse into AST? No, even easier: capture start/end token slice?
              // Wait: nested calls! Let's record code? No, just parse arg expressions with a tiny helper!
              args.push(captureArgRange());
              if (match("op", ")")) break;
              expect("op", ",");
            }
          }
          // Push args in reverse order (last arg first, so arg[0] is on top)
          const savedPos = pos;
          for (let i = args.length - 1; i >= 0; i--) {
            pos = args[i].start;
            compileExpr();
          }
          pos = savedPos;

          const cls = exprType || "object";
          const mIdx = ensureMethod(cls, mTok.val);
          emitOpIdx(OP.CALL, mIdx);
          // Best-effort return type inference for chained calls
          exprType = inferReturnType(mTok.val);
        } else if (peek().type === "op" && (peek().val === "++" || peek().val === "--")) {
          const opStr = next().val;
          emitOp(opStr === "++" ? OP.POST_INC : OP.POST_DEC);
          exprType = "int";
        } else {
          break;
        }
      }
      return exprType;
    };

    const captureArgRange = () => {
      const start = pos;
      let depth = 0;
      while (true) {
        const t = peek();
        if (t.type === "eof") throw new Error(`Line ${t.line}: Unexpected EOF in argument list`);
        if (t.type === "op" && (t.val === "(" || t.val === "[")) depth++;
        else if (t.type === "op" && t.val === ")" && depth === 0) break;
        else if (t.type === "op" && (t.val === ")" || t.val === "]")) depth--;
        else if (t.type === "op" && t.val === "," && depth === 0) break;
        next();
      }
      return { start };
    };

    const compilePrimary = () => {
      const t = next();
      if (t.type === "int") {
        emitOpIdx(OP.PUSH, constInt(t.val));
        return "int";
      }
      if (t.type === "float") {
        emitOpIdx(OP.PUSH, constFloat(t.val));
        return "float";
      }
      if (t.type === "str") {
        emitOpIdx(OP.PUSH, constStr(t.val));
        return "string";
      }
      if (t.type === "op" && t.val === "(") {
        const ty = compileExpr();
        expect("op", ")");
        return ty;
      }
      if (t.type === "id") {
        const lc = t.val.toLowerCase();
        if (lc === "true") {
          emitOpIdx(OP.PUSH, constInt(1));
          return "boolean";
        }
        if (lc === "false" || lc === "null") {
          emitOpIdx(OP.PUSH, constInt(0));
          return "int";
        }
        // Bare function call: either user function or System method!
        if (peek().type === "op" && peek().val === "(") {
          next(); // (
          const args = [];
          if (!match("op", ")")) {
            while (true) {
              args.push(captureArgRange());
              if (match("op", ")")) break;
              expect("op", ",");
            }
          }
          const savedPos = pos;
          if (functions.has(lc)) {
            const fn = functions.get(lc);
            // Push args in reverse order so function's POP_TO pops param0 first
            for (let i = args.length - 1; i >= 0; i--) {
              pos = args[i].start;
              compileExpr();
            }
            pos = savedPos;
            const jOff = emitJump(OP.CALL_GLOBAL);
            if (fn.codeOffset >= 0) patchJump(jOff, fn.codeOffset);
            else fn.callFixups.push(jOff);
            return fn.retType;
          } else {
            // System method call (like getScriptGroup(), setEqBand(...), integerToString(...))
            emitOpIdx(OP.PUSH, sysIdx);
            for (let i = args.length - 1; i >= 0; i--) {
              pos = args[i].start;
              compileExpr();
            }
            pos = savedPos;
            const mIdx = ensureMethod("system", t.val);
            emitOpIdx(OP.CALL, mIdx);
            return inferReturnType(t.val);
          }
        }

        const v = resolveVar(t.val, t.line);
        emitOpIdx(OP.PUSH, v.index);
        return v.type;
      }
      throw new Error(`Line ${t.line}: Unexpected token '${t.val}'`);
    };

    compileBlock();
    emitVoidReturn();
  }

  // Serialize .maki binary
  const parts = [];
  const pushU8 = (v) => parts.push(new Uint8Array([v & 0xff]));
  const pushU16 = (v) => {
    const b = new Uint8Array(2);
    new DataView(b.buffer).setUint16(0, v, true);
    parts.push(b);
  };
  const pushI32 = (v) => {
    const b = new Uint8Array(4);
    new DataView(b.buffer).setInt32(0, v, true);
    parts.push(b);
  };
  const pushU32 = (v) => {
    const b = new Uint8Array(4);
    new DataView(b.buffer).setUint32(0, v >>> 0, true);
    parts.push(b);
  };
  const pushStr = (s) => {
    pushU16(s.length);
    const b = new Uint8Array(s.length);
    for (let i = 0; i < s.length; i++) b[i] = s.charCodeAt(i) & 0xff;
    parts.push(b);
  };

  // Header: "FG", u16(1027), i32(23)
  pushU8(0x46);
  pushU8(0x47);
  pushU16(1027);
  pushI32(23);

  // Classes
  pushI32(classList.length);
  for (const c of classList) {
    const g = c.guid;
    pushU32(parseInt(g.slice(0, 8), 16));
    pushU16(parseInt(g.slice(8, 12), 16));
    pushU16(parseInt(g.slice(12, 16), 16));
    const tail = new Uint8Array(8);
    for (let i = 0; i < 8; i++) tail[i] = parseInt(g.slice(16 + i * 2, 18 + i * 2), 16);
    parts.push(tail);
  }

  // Methods
  pushI32(methodList.length);
  for (const m of methodList) {
    pushU16(0x100 | m.classIndex); // FG v23 class table reference
    pushU16(0);
    pushStr(m.name);
  }

  // Variables (version 23 -> 14 bytes each)
  pushI32(varList.length);
  for (const v of varList) {
    pushU8(v.typeOffset);
    pushU8(v.isObject ? 1 : 0);
    pushU16(0); // subclass
    pushU16(v.u1);
    pushU16(v.u2);
    pushU16(0);
    pushU16(0);
    pushU8(v.global ? 1 : 0);
    pushU8(v.system ? 1 : 0);
  }

  // Constants
  pushI32(constants.length);
  for (const c of constants) {
    pushI32(c.varIndex);
    pushStr(c.value);
  }

  // Bindings
  pushI32(bindings.length);
  for (const b of bindings) {
    pushI32(b.varIndex);
    pushI32(b.methodIndex);
    pushI32(b.codeOffset);
  }

  // Code
  pushI32(code.length);
  parts.push(new Uint8Array(code));

  let total = 0;
  for (const p of parts) total += p.length;
  const out = new Uint8Array(total);
  let off = 0;
  for (const p of parts) {
    out.set(p, off);
    off += p.length;
  }
  return out;
}

function inferReturnType(methodName) {
  const m = methodName.toLowerCase();
  if (m === "getscriptgroup" || m === "getparent" || m === "findobject" || m === "getobject" || m === "enumobject") return "group";
  if (m === "getparentlayout" || m === "getlayout" || m === "getcurlayout" || m === "enumlayout") return "layout";
  if (m === "getcontainer" || m === "enumcontainer") return "container";
  if (m === "getregion") return "region";
  return "guiobject";
}
