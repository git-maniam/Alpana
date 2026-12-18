resource "azurerm_resource_group" "rg" {
  name     = "rg"
  location = "westeurope"
}

resource "azurerm_virtual_network" "vn" {
  name                = "vn"
  location            = "westeurope"
  address_space       = ["10.0.0.0/16"]
  resource_group_name = azurerm_resource_group.rg.name
}

resource "azurerm_subnet" "sn" {
  name                 = "sn"
  address_prefixes     = ["10.0.1.0/24"]
  resource_group_name  = azurerm_resource_group.rg.name
  virtual_network_name = azurerm_virtual_network.vn.name
}

resource "azurerm_application_security_group" "app_asg" {
  resource_group_name = azurerm_resource_group.rg.name
  location            = azurerm_resource_group.rg.location
  name                = "app_asg"
}

resource "azurerm_application_security_group" "web_asg" {
  resource_group_name = azurerm_resource_group.rg.name
  location            = azurerm_resource_group.rg.location
  name                = "web_asg"
}

resource "azurerm_network_security_group" "app_nsg" {
  resource_group_name = azurerm_resource_group.rg.name
  location            = azurerm_resource_group.rg.location
  name                = "app_nsg"
}

resource "azurerm_network_security_rule" "app_from_web" {
  resource_group_name                        = azurerm_resource_group.rg.name
  access                                     = "Allow"
  destination_application_security_group_ids = [azurerm_application_security_group.app_asg.id]
  destination_port_range                     = "5432"
  direction                                  = "Inbound"
  name                                       = "app_from_web"
  network_security_group_name                = azurerm_network_security_group.app_nsg.name
  priority                                   = 100
  protocol                                   = "Tcp"
  source_application_security_group_ids      = [azurerm_application_security_group.web_asg.id]
  source_port_range                          = "*"
}

resource "azurerm_network_interface" "app_nic" {
  resource_group_name = azurerm_resource_group.rg.name
  location            = azurerm_resource_group.rg.location
  name                = "app_nic"

  ip_configuration {
    name                          = "internal"
    private_ip_address_allocation = "Dynamic"
    subnet_id                     = azurerm_subnet.sn.id
  }
}

resource "azurerm_linux_virtual_machine" "app" {
  name                  = "app"
  location              = "westeurope"
  size                  = "Standard_B1s"
  admin_username        = "adminuser"
  resource_group_name   = azurerm_resource_group.rg.name
  network_interface_ids = [azurerm_network_interface.app_nic.id]

  admin_ssh_key {
    username   = "adminuser"
    public_key = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIExample"
  }

  source_image_reference {
    publisher = "Canonical"
    offer     = "x"
    sku       = "y"
    version   = "latest"
  }

  os_disk {
    caching              = "ReadWrite"
    storage_account_type = "Standard_LRS"
  }
}

resource "azurerm_network_interface" "web_nic" {
  resource_group_name = azurerm_resource_group.rg.name
  location            = azurerm_resource_group.rg.location
  name                = "web_nic"

  ip_configuration {
    name                          = "internal"
    private_ip_address_allocation = "Dynamic"
    subnet_id                     = azurerm_subnet.sn.id
  }
}

resource "azurerm_linux_virtual_machine" "web" {
  name                  = "web"
  location              = "westeurope"
  size                  = "Standard_B1s"
  admin_username        = "adminuser"
  resource_group_name   = azurerm_resource_group.rg.name
  network_interface_ids = [azurerm_network_interface.web_nic.id]

  admin_ssh_key {
    username   = "adminuser"
    public_key = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIExample"
  }

  source_image_reference {
    publisher = "Canonical"
    offer     = "x"
    sku       = "y"
    version   = "latest"
  }

  os_disk {
    caching              = "ReadWrite"
    storage_account_type = "Standard_LRS"
  }
}

resource "azurerm_network_interface_application_security_group_association" "app_asg" {
  application_security_group_id = azurerm_application_security_group.app_asg.id
  network_interface_id          = azurerm_network_interface.app_nic.id
}

resource "azurerm_network_interface_application_security_group_association" "web_asg" {
  application_security_group_id = azurerm_application_security_group.web_asg.id
  network_interface_id          = azurerm_network_interface.web_nic.id
}

resource "azurerm_network_interface_security_group_association" "app_nsg" {
  network_interface_id      = azurerm_network_interface.app_nic.id
  network_security_group_id = azurerm_network_security_group.app_nsg.id
}
