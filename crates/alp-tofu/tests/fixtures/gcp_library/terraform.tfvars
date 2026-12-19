project_id          = "grad-college-lms-prod"
region              = "us-central1"
environment         = "prod"
college_prefix      = "gradlib"
subnet_cidr         = "10.20.0.0/24"
db_tier             = "db-custom-2-7680"
deletion_protection = true

app_container_image = "us-central1-docker.pkg.dev/grad-college-lms-prod/lms/web:1.0.0"
library_app_domain  = "library.gradcollege.edu"

college_idp_entity_id = "https://idp.gradcollege.edu/saml2/metadata"
college_idp_sso_url   = "https://idp.gradcollege.edu/saml2/sso"
college_idp_x509_cert = <<-EOT
-----BEGIN CERTIFICATE-----
REPLACE_WITH_COLLEGE_IDP_X509_CERTIFICATE
-----END CERTIFICATE-----
EOT

pluralsight_sp_entity_id = "https://sso.pluralsight.com/sp/metadata"
pluralsight_acs_url      = "https://sso.pluralsight.com/sp/ACS.saml2"

pluralsight_saml_signing_key = <<-EOT
-----BEGIN PRIVATE KEY-----
REPLACE_WITH_SAML_ASSERTION_SIGNING_PRIVATE_KEY
-----END PRIVATE KEY-----
EOT

pluralsight_saml_signing_cert = <<-EOT
-----BEGIN CERTIFICATE-----
REPLACE_WITH_SAML_ASSERTION_SIGNING_PUBLIC_CERT
-----END CERTIFICATE-----
EOT
