use super::super::super::*;
use serde_json::{json, Value};
pub(super) trait C {
    fn c(&self) -> Value;
}
macro_rules! leaf {($($t:ty),*)=>{$(impl C for $t {fn c(&self)->Value {json!(self)}})*}}
leaf!(String, usize, i64, bool, u8);
impl<T: C> C for Vec<T> {
    fn c(&self) -> Value {
        Value::Array(self.iter().map(C::c).collect())
    }
}
impl<T: C> C for Option<T> {
    fn c(&self) -> Value {
        self.as_ref().map_or(Value::Null, C::c)
    }
}
impl<A: C, B: C> C for (A, B) {
    fn c(&self) -> Value {
        json!([self.0.c(), self.1.c()])
    }
}
impl C for Point {
    fn c(&self) -> Value {
        json!([self.0, self.1])
    }
}
impl C for Extent {
    fn c(&self) -> Value {
        json!({"start":self.start.c(),"end":self.end.c()})
    }
}
impl C for crate::transport::TransportSite {
    fn c(&self) -> Value {
        json!(self)
    }
}
impl C for ArgTypeRecord {
    fn c(&self) -> Value {
        match self {
            Self::Known(s) => json!({"Known":s}),
            Self::Member {
                owner,
                member,
                receiver_args,
                call,
            } => {
                json!({"Member":{"owner":owner,"member":member,"receiver_args":receiver_args,"call":call}})
            }
        }
    }
}
impl C for UsingRecord {
    fn c(&self) -> Value {
        match self {
            Self::Alias {
                alias,
                target,
                global,
                namespace,
            } => {
                json!({"Alias":{"alias":alias,"target":target,"global":global,"namespace":namespace}})
            }
            Self::Plain {
                text,
                global,
                namespace,
            } => json!({"Plain":{"text":text,"global":global,"namespace":namespace}}),
        }
    }
}
impl C for DefRecord {
    fn c(&self) -> Value {
        let Self {
            id,
            name,
            namespace,
            kind,
            line,
            methods,
            properties,
            fields,
            private_members,
            method_returns,
            extension_methods,
            bases,
            type_params,
            base_generic_args,
            test_methods,
            property_types,
            field_types,
            method_return_args,
            non_public_methods,
            method_arities,
            method_type_arities,
            method_type_param_sites,
            method_params,
            explicit_overloads,
            override_methods,
            lookup,
            base_type_args,
            property_message_args,
            array_message_bases,
            delegate_signature,
            end_line,
            extent,
        } = self;
        json!({"id":id.c(),"name":name.c(),"namespace":namespace.c(),"kind":kind.c(),"line":line.c(),"methods":methods.c(),"properties":properties.c(),"fields":fields.c(),"private_members":private_members.c(),"method_returns":method_returns.c(),"extension_methods":extension_methods.c(),"bases":bases.c(),"type_params":type_params.c(),"base_generic_args":base_generic_args.c(),"test_methods":test_methods.c(),"property_types":property_types.c(),"field_types":field_types.c(),"method_return_args":method_return_args.c(),"non_public_methods":non_public_methods.c(),"method_arities":method_arities.c(),"method_type_arities":method_type_arities.c(),"method_type_param_sites":method_type_param_sites.c(),"method_params":method_params.c(),"explicit_overloads":explicit_overloads.c(),"override_methods":override_methods.c(),"lookup":lookup.c(),"base_type_args":base_type_args.c(),"property_message_args":property_message_args.c(),"array_message_bases":array_message_bases.c(),"delegate_signature":delegate_signature.c(),"end_line":end_line.c(),"extent":extent.c()})
    }
}
impl C for LookupFacts {
    fn c(&self) -> Value {
        json!(self)
    }
}
impl C for DelegateSignature {
    fn c(&self) -> Value {
        let Self {
            returns,
            type_params,
        } = self;
        json!({"returns":returns.c(),"type_params":type_params.c()})
    }
}
impl C for LambdaShape {
    fn c(&self) -> Value {
        let Self {
            value_only,
            implicitly_typed,
        } = self;
        json!({"value_only":value_only.c(),"implicitly_typed":implicitly_typed.c()})
    }
}
impl C for PublishRecord {
    fn c(&self) -> Value {
        let Self {
            verb,
            message,
            namespace,
            line,
            outer_types,
            enclosing_method,
            arg_count,
            enclosing_call,
        } = self;
        json!({"verb":verb.c(),"message":message.c(),"namespace":namespace.c(),"line":line.c(),"outer_types":outer_types.c(),"enclosing_method":enclosing_method.c(),"arg_count":arg_count.c(),"enclosing_call":enclosing_call.c()})
    }
}
impl C for EnclosingCallFact {
    fn c(&self) -> Value {
        let Self {
            verb,
            arg_position,
            arg_count,
        } = self;
        json!({"verb":verb.c(),"arg_position":arg_position.c(),"arg_count":arg_count.c()})
    }
}
impl C for ExtensionMethod {
    fn c(&self) -> Value {
        let Self {
            name,
            this_type,
            arity_min,
            arity_max,
            this_args,
            type_param_count,
        } = self;
        json!({"name":name.c(),"this_type":this_type.c(),"arity_min":arity_min.c(),"arity_max":arity_max.c(),"this_args":this_args.c(),"type_param_count":type_param_count.c()})
    }
}
impl C for RefRecord {
    fn c(&self) -> Value {
        let Self {
            kind,
            name,
            qualified,
            member,
            line,
            namespace,
            type_arg_count,
            generic,
            receiver_type,
            receiver_type_qualified,
            arg_count,
            receiver_args,
            outer_types,
            args,
            receiver_property_owner,
            receiver_call_owner,
            receiver_call_member,
            receiver_base,
            receiver_awaited,
            receiver_local,
            receiver_lambda,
            receiver_nullable,
            lambda_arg_arity,
            method_type_arg_count,
            lambda_arg_shape,
            arg_types,
            at,
            type_parameter,
            unqualified_call,
            unqualified_read,
            read_as_qualifier,
        } = self;
        json!({"kind":kind.c(),"name":name.c(),"qualified":qualified.c(),"member":member.c(),"line":line.c(),"namespace":namespace.c(),"type_arg_count":type_arg_count.c(),"generic":generic.c(),"receiver_type":receiver_type.c(),"receiver_type_qualified":receiver_type_qualified.c(),"arg_count":arg_count.c(),"receiver_args":receiver_args.c(),"outer_types":outer_types.c(),"args":args.c(),"receiver_property_owner":receiver_property_owner.c(),"receiver_call_owner":receiver_call_owner.c(),"receiver_call_member":receiver_call_member.c(),"receiver_base":receiver_base.c(),"receiver_awaited":receiver_awaited.c(),"receiver_local":receiver_local.c(),"receiver_lambda":receiver_lambda.c(),"receiver_nullable":receiver_nullable.c(),"lambda_arg_arity":lambda_arg_arity.c(),"method_type_arg_count":method_type_arg_count.c(),"lambda_arg_shape":lambda_arg_shape.c(),"arg_types":arg_types.c(),"at":at.c(),"type_parameter":type_parameter.c(),"unqualified_call":unqualified_call.c(),"unqualified_read":unqualified_read.c(),"read_as_qualifier":read_as_qualifier.c()})
    }
}
impl C for Extraction {
    fn c(&self) -> Value {
        let Self {
            purpose,
            defs,
            usings,
            refs,
            names,
            registrations,
            publishes,
            handler_registrations,
            transport,
        } = self;
        json!({"purpose":purpose.c(),"defs":defs.c(),"usings":usings.c(),"refs":refs.c(),"names":names.c(),"registrations":registrations.c(),"publishes":publishes.c(),"handler_registrations":handler_registrations.c(),"transport":transport.c()})
    }
}
impl C for HandlerRegistrationRecord {
    fn c(&self) -> Value {
        let Self {
            handler,
            namespace,
            line,
        } = self;
        json!({"handler":handler.c(),"namespace":namespace.c(),"line":line.c()})
    }
}
impl C for RegistrationRecord {
    fn c(&self) -> Value {
        let Self {
            service,
            implementation,
            namespace,
            line,
        } = self;
        json!({"service":service.c(),"implementation":implementation.c(),"namespace":namespace.c(),"line":line.c()})
    }
}
impl C for NameRecord {
    fn c(&self) -> Value {
        let Self {
            name,
            kind,
            line,
            owner,
        } = self;
        json!({"name":name.c(),"kind":kind.c(),"line":line.c(),"owner":owner.c()})
    }
}
impl C for LambdaSlot {
    fn c(&self) -> Value {
        let Self {
            owner,
            member,
            arg_count,
            arg_index,
            arity,
            index,
        } = self;
        json!({"owner":owner.c(),"member":member.c(),"arg_count":arg_count.c(),"arg_index":arg_index.c(),"arity":arity.c(),"index":index.c()})
    }
}
impl C for Fact {
    fn c(&self) -> Value {
        let Self {
            type_name,
            qualified_type,
            descriptor,
            receiver_admissible,
            args,
            call,
            awaited,
            is_array,
            nullable,
            lambda,
        } = self;
        json!({"type_name":type_name.c(),"qualified_type":qualified_type.c(),"descriptor":descriptor.c(),"receiver_admissible":receiver_admissible.c(),"args":args.c(),"call":call.c(),"awaited":awaited.c(),"is_array":is_array.c(),"nullable":nullable.c(),"lambda":lambda.c()})
    }
}
