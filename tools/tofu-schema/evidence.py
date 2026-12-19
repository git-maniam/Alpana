#!/usr/bin/env python3
"""T1 evidence (docs/OPENTOFU.md §17): extract facts for chosen resource types.

In an empty directory holding a `required_providers` block with an exact version:
    tofu init && tofu providers schema -json > schema.json
    python3 -I tools/tofu-schema/evidence.py aws 6.75.0 schema.json > docs/opentofu/evidence-aws.md

The schema has no ConflictsWith / ExactlyOneOf / RequiredWith rules and no
semantics (for example subnet counts); those still need provider documentation.
"""

import json
import sys

PREFIX = {"aws": "aws_", "azurerm": "azurerm_", "google": "google_"}

TYPES = {
    "aws": """vpc subnet internet_gateway nat_gateway eip route_table route_table_association
        security_group vpc_security_group_ingress_rule vpc_security_group_egress_rule lb
        lb_target_group lb_target_group_attachment lb_listener instance launch_template
        autoscaling_group lambda_function lambda_permission lambda_event_source_mapping ecs_cluster
        ecs_service ecs_task_definition eks_cluster db_subnet_group elasticache_subnet_group db_instance rds_cluster
        dynamodb_table elasticache_replication_group s3_bucket
        s3_bucket_server_side_encryption_configuration s3_bucket_notification cloudfront_distribution
        route53_zone route53_record wafv2_web_acl acm_certificate apigatewayv2_api sqs_queue
        sns_topic sns_topic_subscription cloudwatch_event_rule cloudwatch_event_target
        sfn_state_machine iam_role iam_policy iam_role_policy_attachment iam_instance_profile
        kms_key secretsmanager_secret secretsmanager_secret_version ec2_transit_gateway autoscaling_attachment sqs_queue_policy sns_topic_policy
        cloudwatch_log_group kinesis_stream athena_workgroup redshift_cluster opensearch_domain cognito_user_pool codecommit_repository cloudtrail guardduty_detector neptune_cluster appsync_graphql_api backup_vault globalaccelerator_accelerator batch_compute_environment cloudformation_stack sagemaker_notebook_instance elastic_beanstalk_application emr_cluster macie2_account securityhub_account xray_group appmesh_mesh lightsail_instance iot_thing efs_file_system ecr_repository ebs_volume docdb_cluster ses_domain_identity fsx_lustre_file_system glue_job codebuild_project codepipeline msk_cluster ssm_parameter apprunner_service""",
    "azurerm": """resource_group virtual_network subnet network_security_group network_security_rule
        subnet_network_security_group_association application_security_group public_ip nat_gateway
        application_gateway lb lb_backend_address_pool
        network_interface_backend_address_pool_association linux_virtual_machine
        windows_virtual_machine network_interface linux_virtual_machine_scale_set kubernetes_cluster
        container_app_environment container_app service_plan linux_web_app linux_function_app
        function_app_flex_consumption storage_account storage_container mssql_server mssql_database
        postgresql_flexible_server cosmosdb_account managed_redis redis_cache key_vault key_vault_key
        user_assigned_identity role_assignment servicebus_namespace eventhub_namespace
        eventgrid_system_topic eventgrid_event_subscription api_management cdn_frontdoor_profile
        dns_zone firewall log_analytics_workspace application_insights disk_encryption_set
        storage_account_customer_managed_key
        network_interface_application_security_group_association
        network_interface_security_group_association
        container_registry data_factory databricks_workspace stream_analytics_job search_service cognitive_account mysql_flexible_server local_network_gateway bastion_host route_table network_watcher recovery_services_vault automation_account logic_app_workflow static_web_app app_configuration batch_account shared_image_gallery virtual_wan dashboard_grafana communication_service maps_account digital_twins_instance notification_hub_namespace netapp_account virtual_desktop_host_pool managed_disk cdn_profile virtual_network_gateway express_route_circuit traffic_manager_profile private_endpoint container_group iothub signalr_service kusto_cluster machine_learning_workspace""",
    "google": """compute_network compute_subnetwork compute_firewall compute_router
        compute_router_nat compute_address compute_instance compute_instance_template
        compute_region_instance_group_manager compute_backend_service compute_url_map
        compute_target_https_proxy compute_global_forwarding_rule
        compute_region_network_endpoint_group container_cluster container_node_pool
        cloud_run_v2_service cloudfunctions2_function sql_database_instance sql_database sql_user
        spanner_instance bigtable_instance firestore_database redis_instance storage_bucket
        storage_bucket_iam_member bigquery_dataset bigquery_table pubsub_topic pubsub_subscription
        eventarc_trigger service_account project_iam_member kms_key_ring kms_crypto_key
        kms_crypto_key_iam_member secret_manager_secret secret_manager_secret_version
        dns_managed_zone compute_security_policy
        logging_project_sink artifact_registry_repository cloud_tasks_queue dataflow_job dataproc_cluster composer_environment compute_disk compute_ha_vpn_gateway apigee_organization workflows_workflow data_fusion_instance network_connectivity_hub compute_interconnect_attachment privateca_ca_pool scc_source healthcare_dataset app_engine_application dataplex_lake cloud_ids_endpoint clouddeploy_delivery_pipeline compute_backend_bucket vertex_ai_endpoint dataproc_metastore_service iam_workload_identity_pool bigquery_analytics_hub_data_exchange compute_route storage_transfer_job""",
}


def walk(block, prefix=""):
    """Returns (required, write_only) paths. Nested requirements count only under required blocks."""
    required, write_only = [], []
    for name, attr in sorted(block.get("attributes", {}).items()):
        if attr.get("required"):
            required.append(prefix + name)
        if attr.get("write_only"):
            write_only.append(prefix + name)
    for name, nested in sorted(block.get("block_types", {}).items()):
        inner_required, inner_write_only = walk(nested["block"], f"{prefix}{name}.")
        write_only += inner_write_only
        if nested.get("min_items", 0):
            required += [f"[{prefix}{name}]"] + inner_required
    return required, write_only


def main(provider, version, path):
    with open(path, encoding="utf-8") as handle:
        schemas = json.load(handle)["provider_schemas"]
    ((source, schema),) = schemas.items()
    resources = schema["resource_schemas"]
    print(f"# {provider} schema evidence\n")
    print(f"Source: `tofu providers schema -json` for `{source}` {version}, generated by")
    print("`tools/tofu-schema/evidence.py`. `[x]` is a required block.\n")
    print("| Type | Required | Write-only |")
    print("|---|---|---|")
    missing = []
    for short in TYPES[provider].split():
        name = PREFIX[provider] + short
        if name not in resources:
            missing.append(name)
            continue
        required, write_only = walk(resources[name]["block"])
        print(f"| `{name}` | {', '.join(required) or '–'} | {', '.join(write_only) or '–'} |")
    print(f"\nTypes checked: {len(TYPES[provider].split())}. Missing: {', '.join(missing) or 'none'}.")


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2], sys.argv[3])
