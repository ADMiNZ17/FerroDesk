mod ai;
mod ai_backends;
mod chatbot;
mod claims;
mod commands;
mod company;
mod cuda_runtime;
mod db;
mod excel;
mod gridcraft_engine;
mod hardware;
mod inventory;
mod npu;
mod phase3;
mod workspace;
mod xlsx_studio;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|_app| {
            let ssm_root = workspace::resolve_ssm_root();
            let newly_seeded = workspace::ensure_all_master_templates(&ssm_root).unwrap_or_default();
            let conn = db::init_database(&ssm_root)?;
            if !newly_seeded.is_empty() && company::is_setup_completed(&conn) {
                let _ = company::sync_all_templates_company_and_logos(&ssm_root, &conn, false);
            }
            let _ = claims::sync_all_claims_to_documents(&conn, &ssm_root);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_workspace_status,
            commands::get_dashboard_snapshot,
            commands::simulate_background_job,
            commands::create_contact,
            commands::update_contact,
            commands::delete_contact,
            commands::get_next_doc_no,
            commands::check_doc_no_availability,
            commands::get_document_detail,
            commands::create_filing,
            commands::update_document_status,
            commands::discard_draft_document,
            commands::sync_workspace_database,
            commands::export_document_pdf,
            commands::open_workspace_file,
            commands::open_external_url,
            commands::create_cashflow_entry,
            commands::attach_cashflow_receipt,
            commands::toggle_cashflow_reconciled,
            commands::delete_cashflow_entry,
            commands::create_fixed_asset,
            commands::dispose_fixed_asset,
            commands::delete_fixed_asset,
            commands::update_tcc_checklist_status,
            commands::export_tcc_tax_pack,
            commands::get_ai_settings,
            commands::save_ai_settings,
            commands::probe_lemonade_server,
            commands::list_lemonade_models,
            commands::pull_lemonade_model,
            commands::delete_lemonade_model,
            commands::get_npu_status,
            commands::test_npu_benchmark,
            commands::suggest_cashflow_category,
            commands::get_chat_history,
            commands::send_chat_prompt,
            commands::archive_and_reset_chat,
            commands::clear_chat_history,
            commands::list_chat_log_archives,
            commands::get_bootstrap_status,
            commands::set_workspace_root,
            commands::set_active_ai_framework,
            commands::restore_existing_workspace,
            commands::detect_system_hardware,
            commands::detect_hardware_summary,
            commands::get_compiled_ai_frameworks,
            commands::probe_ai_framework,
            commands::get_cuda_runtime_status,
            commands::ensure_cuda_llama_server_binary,
            commands::start_cuda_llama_server,
            commands::stop_cuda_llama_server,
            commands::run_cuda_worker_benchmark,
            commands::get_company_profile,
            commands::save_company_setup,
            commands::upload_company_logo,
            commands::remove_company_logo,
            commands::get_company_logos,
            commands::get_company_logo_data_url,
            commands::list_xlsx_files,
            commands::read_xlsx_workbook,
            commands::save_xlsx_edits,
            commands::save_xlsx_images,
            commands::create_xlsx_file,
            commands::import_xlsx_file,
            commands::sync_xlsx_to_database,
            commands::add_xlsx_sheet,
            commands::gridcraft_get_meta,
            commands::gridcraft_evaluate_workbook,
            commands::gridcraft_fill_down,
            commands::list_expense_claims,
            commands::get_expense_claim_detail,
            commands::scan_claim_pdfs,
            commands::submit_claim_pdf,
            commands::create_expense_claim,
            commands::approve_expense_claim,
            commands::delete_expense_claim,
            commands::ensure_claim_template,
            commands::restore_missing_templates,
            commands::list_inventory_items,
            commands::get_warehouse_summary,
            commands::get_inventory_item_detail,
            commands::save_inventory_item,
            commands::record_stock_movement,
            commands::upload_inventory_image,
            commands::get_inventory_image_data_url,
            commands::delete_inventory_item
        ])
        .build(tauri::generate_context!())
        .expect("error while building FerroDesk")
        .run(|_app, event| {
            if let tauri::RunEvent::Exit = event {
                cuda_runtime::shutdown_all();
            }
        });
}
