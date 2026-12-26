using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;
using Microsoft.CodeAnalysis.Operations;

namespace ScoutSemantic;

/// <summary>
/// The <c>name</c> shape: a bare identifier that the compiler binds, without doubt, to a
/// field, a property or a constant whose value the program reads. The rule is stated on
/// syntax and symbols alone and owes nothing to what devscout extracts, because devscout is
/// scored against it.
/// </summary>
internal static class NameReads
{
    public const string Shape = "name";

    public const string Read = "read";

    /// <summary>
    /// The field, property or event that <paramref name="name"/> binds and what the program
    /// does with it there, else null. Only <see cref="Read"/> takes its value.
    /// </summary>
    public static (ISymbol Symbol, string Role)? Bound(SemanticModel model, IdentifierNameSyntax name)
    {
        var symbol = model.GetSymbolInfo(name).Symbol;
        return symbol switch
        {
            IEventSymbol => (symbol, "event"),
            not (IFieldSymbol or IPropertySymbol) => null,
            _ when NamesNoValue(name) => (symbol, "selector"),
            _ when IsWritten(name) => (symbol, "written"),
            _ when IsInsideNameOf(model, name) => (symbol, "nameof"),
            _ => (symbol, Read),
        };
    }

    // The member half of an access belongs to the `access` and `conditional` shapes. A name
    // before `=` or `:` in an attribute, an anonymous object or a pattern selects a member
    // and reads nothing by itself.
    private static bool NamesNoValue(IdentifierNameSyntax name) => name.Parent switch
    {
        MemberAccessExpressionSyntax access => access.Name == name,
        MemberBindingExpressionSyntax => true,
        NameEqualsSyntax => true,
        NameColonSyntax => true,
        _ => false,
    } || SelectsPatternMember(name);

    // `{ A.B: 1 }`: every part of the path selects a member.
    private static bool SelectsPatternMember(IdentifierNameSyntax name)
    {
        SyntaxNode node = name;
        while (node.Parent is MemberAccessExpressionSyntax access)
        {
            node = access;
        }

        return node.Parent is ExpressionColonSyntax colon && colon.Expression == node;
    }

    // Whether the name itself is assigned, wholly or in part, or handed out by reference.
    // `X.Y = 1` and `X[0]++` read `X`. An `in` argument reads its value.
    private static bool IsWritten(IdentifierNameSyntax name)
    {
        SyntaxNode node = name;
        while (true)
        {
            switch (node.Parent)
            {
                case ParenthesizedExpressionSyntax:
                case PostfixUnaryExpressionSyntax forgiving
                    when forgiving.IsKind(SyntaxKind.SuppressNullableWarningExpression):
                    node = node.Parent;
                    continue;

                case ArgumentSyntax { Parent: TupleExpressionSyntax tuple }:
                    return IsDeconstructionTarget(tuple);

                case ArgumentSyntax argument:
                    return argument.RefKindKeyword.IsKind(SyntaxKind.RefKeyword)
                        || argument.RefKindKeyword.IsKind(SyntaxKind.OutKeyword);

                case AssignmentExpressionSyntax assignment:
                    return assignment.Left == node;

                case PrefixUnaryExpressionSyntax prefix:
                    return prefix.IsKind(SyntaxKind.PreIncrementExpression)
                        || prefix.IsKind(SyntaxKind.PreDecrementExpression)
                        || prefix.IsKind(SyntaxKind.AddressOfExpression);

                case PostfixUnaryExpressionSyntax postfix:
                    return postfix.IsKind(SyntaxKind.PostIncrementExpression)
                        || postfix.IsKind(SyntaxKind.PostDecrementExpression);

                case RefExpressionSyntax:
                    return true;

                default:
                    return false;
            }
        }
    }

    private static bool IsDeconstructionTarget(TupleExpressionSyntax tuple)
    {
        SyntaxNode node = tuple;
        while (true)
        {
            switch (node.Parent)
            {
                case ParenthesizedExpressionSyntax:
                    node = node.Parent;
                    continue;
                case ArgumentSyntax { Parent: TupleExpressionSyntax outer }:
                    node = outer;
                    continue;
                case AssignmentExpressionSyntax assignment:
                    return assignment.Left == node;
                default:
                    return false;
            }
        }
    }

    private static bool IsInsideNameOf(SemanticModel model, IdentifierNameSyntax name) => name
        .Ancestors()
        .OfType<InvocationExpressionSyntax>()
        .Any(call => call.Expression is IdentifierNameSyntax { Identifier.ValueText: "nameof" }
            && model.GetOperation(call) is INameOfOperation);
}
