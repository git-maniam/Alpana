output "portal_url" {
  description = "HTTPS URL of the Student Portal"
  value       = "https://${azurerm_linux_web_app.portal.default_hostname}"
}

output "storage_account_name" {
  description = "Storage account name for student files"
  value       = azurerm_storage_account.main.name
}

output "key_vault_uri" {
  description = "URI of the Azure Key Vault"
  value       = azurerm_key_vault.main.vault_uri
}