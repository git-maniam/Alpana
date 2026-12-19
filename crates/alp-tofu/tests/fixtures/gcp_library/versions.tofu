terraform {
  required_version = ">= 1.7.0"

  required_providers {
    google = {
      source  = "hashicorp/google"
      version = "~> 6.14"
    }
    random = {
      source  = "hashicorp/random"
      version = "~> 3.6"
    }
  }

  # Optional: Remote state stored in Google Cloud Storage (GCS)
  # Uncomment after creating the state bucket.
  # backend "gcs" {
  #   bucket = "grad-college-lms-tfstate"
  #   prefix = "library-management/prod"
  # }

  # Optional: OpenTofu native state & plan encryption using Google Cloud KMS
  # Uncomment and point to an existing Cloud KMS CryptoKey to encrypt state at rest.
  # encryption {
  #   key_provider "gcp_kms" "state_key" {
  #     kms_encryption_key = "projects/grad-college-lms-prod/locations/us-central1/keyRings/tofu-state-ring/cryptoKeys/lms-state-key"
  #     key_length         = 32
  #   }
  #
  #   method "aes_gcm" "state_method" {
  #     keys = key_provider.gcp_kms.state_key
  #   }
  #
  #   state {
  #     method   = method.aes_gcm.state_method
  #     enforced = true
  #   }
  #
  #   plan {
  #     method   = method.aes_gcm.state_method
  #     enforced = true
  #   }
  # }
}
