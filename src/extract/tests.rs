use super::*;

/// A member reference with a receiver in the source. The tests of receiver
/// facts read these alone; a name without one has tests of its own.
fn names_a_written_receiver(r: &RefRecord) -> bool {
    r.kind == "uses-member" && !r.unqualified_call && !r.unqualified_read
}

fn extract_src(src: &str) -> Extraction {
    extract(src)
}

fn find_def<'a>(e: &'a Extraction, id: &str) -> Option<&'a DefRecord> {
    e.defs.iter().find(|d| d.id == id)
}

mod alias_namespace_fact;
mod arg_count_fact;
mod argument_types_fact;
mod as_cast_receiver;
mod bus_facts;
mod chain_tail_and_lambda_element;
mod def_member_facts;
mod delegate_arg_arity_fact;
mod explicit_implementation_facts;
mod explicit_overload_marks;
mod extension_method_facts;
mod foreach_element_fact;
mod fqn;
mod generic_arity;
mod generic_foreach;
mod handler_registration_fact;
mod lambda_shape_fact;
mod lambda_slot_fact;
mod lookup_facts;
mod member_scope_facts;
mod method_params_fact;
mod method_type_arity_facts;
mod misc_ref_edge_cases;
mod names_list;
mod outer_types_stack;
mod own_member_calls;
mod own_member_reads;
mod points;
mod preproc_duplicate_header;
mod preproc_fluent_chain;
mod property_types_fact;
mod publish_message_qualifier;
mod qualified_path_tokens;
mod qualifier_capture;
mod receiver_facts;
mod registration_fact;
mod reserved_method_params_keys;
mod rs_attrs;
mod rs_facts;
mod rs_fragment;
mod rs_fragment_cost;
mod rs_macro_scan;
mod rs_purpose;
mod rs_sites;
mod stage4_receivers;
mod test_methods_fact;
mod ts_component;
mod ts_escaped_strings;
mod ts_file_scope;
mod ts_purpose;
mod ts_ref_fragment;
mod ts_string_value;
mod type_param_site_facts;
mod using_aliases;
mod using_comment_extras;
mod using_namespace_fact;

mod private_member_facts;

mod comment_extras;

mod ts_nested;
