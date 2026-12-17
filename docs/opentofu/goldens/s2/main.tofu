resource "azurerm_resource_group" "rg" {
  location = "eastus"
  name     = "example-rg"
}

resource "azurerm_key_vault" "kv" {
  resource_group_name        = azurerm_resource_group.rg.name
  location                   = "eastus"
  name                       = "example-kv"
  sku_name                   = "standard"
  tenant_id                  = "00000000-0000-0000-0000-000000000000"
  rbac_authorization_enabled = true
}

resource "azurerm_virtual_network" "net" {
  name                = "example-net"
  resource_group_name = azurerm_resource_group.rg.name
  location            = "eastus"
  address_space       = ["10.0.0.0/16"]
}

resource "azurerm_subnet" "sub" {
  name                 = "example-sub"
  resource_group_name  = azurerm_resource_group.rg.name
  virtual_network_name = azurerm_virtual_network.net.name
  address_prefixes     = ["10.0.1.0/24"]
}

resource "azurerm_kubernetes_cluster" "aks" {
  resource_group_name = azurerm_resource_group.rg.name
  dns_prefix          = "example"
  location            = "eastus"
  name                = "example-aks"

  node_provisioning_profile {
    mode = "Manual"
  }

  default_node_pool {
    vnet_subnet_id = azurerm_subnet.sub.id
    name           = "default"
    node_count     = 1
    vm_size        = "Standard_D2s_v3"
  }

  identity {
    type = "SystemAssigned"
  }
}

resource "azurerm_role_assignment" "aks_kv" {
  principal_id         = azurerm_kubernetes_cluster.aks.identity[0].principal_id
  role_definition_name = "Key Vault Secrets User"
  scope                = azurerm_key_vault.kv.id
}
