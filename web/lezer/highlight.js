import { styleTags, tags as t } from "@lezer/highlight";

export const althreadHighlight = styleTags({
	// Keywords
	"main program shared import fn always check PrivateDirective/...":
		t.moduleKeyword,
	"let const channel label": t.definitionKeyword,
	"if else while for loop in break continue return await seq first receive send run":
		t.controlKeyword,
	"AtomicStatement/atomic AtomicStatement/@": t.modifier,
	as: t.operatorKeyword,
	// Formulas
	"TemporalExpression/always TemporalExpression/eventually TemporalExpression/until exists":
		t.special(t.keyword),

	// Names
	LocalVariableName: t.variableName,
	SharedVariableName: t.propertyName,
	"self Dollar": t.self,
	PropertyName: t.propertyName,
	LabelName: t.labelName,
	TypeName: t.typeName,
	ProgName: t.className,
	"FunctionBlock/FnName": t.function(t.definition(t.variableName)),
	"CallExpression/Variable/LocalVariableName CallExpression/Variable/SharedVariableName CallExpression/MemberExpression/PropertyName":
		t.function(t.variableName),
	"ImportPath ImportAlias": t.namespace,
	"ChannelPath ChannelPath/in": t.propertyName,

	// Literals
	Number: t.number,
	String: t.string,
	BooleanLiteral: t.bool,
	null: t.null,

	// Operators and punctuation
	"=": t.definitionOperator,
	ArithOp: t.arithmeticOperator,
	LogicOp: t.logicOperator,
	BitOp: t.bitwiseOperator,
	"CompareOp ..": t.compareOperator,
	"-> =>": t.function(t.punctuation),
	"( )": t.paren,
	"[ ]": t.squareBracket,
	"{ }": t.brace,
	".": t.derefOperator,
	", ; : ImportSlash": t.separator,

	LineComment: t.lineComment,
	BlockComment: t.blockComment,
});
