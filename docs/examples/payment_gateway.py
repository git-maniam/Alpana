from diagrams import Diagram, Cluster, Edge
from diagrams.aws.analytics import Redshift
from diagrams.aws.compute import ECS, Lambda
from diagrams.aws.integration import SNS, SQS
from diagrams.aws.network import ALB, APIGateway, CloudFront
from diagrams.aws.security import IAM, SecretsManager, WAF
from diagrams.generic.device import Mobile
from diagrams.onprem.client import Client, Users
from diagrams.onprem.database import PostgreSQL
from diagrams.onprem.inmemory import Redis
from diagrams.onprem.logging import Fluentd
from diagrams.onprem.monitoring import Prometheus
from diagrams.onprem.queue import Kafka
from diagrams.onprem.security import Vault
from diagrams.saas.alerting import Pagerduty

with Diagram("Payment Gateway Architecture", filename="payment_gateway", show=False, direction="LR"):
    with Cluster("Clients"):
        web_checkout = Client("Web Checkout")
        mobile_app = Mobile("Mobile App")
        merchant_api = Users("Merchant API")

    with Cluster("Edge"):
        cdn = CloudFront("CDN")
        waf = WAF("WAF")
        api_gw = APIGateway("API Gateway")
        lb = ALB("Load Balancer")

    with Cluster("Payment Core"):
        with Cluster("Transaction Processing"):
            orchestrator = ECS("Payment Orchestrator")
            idempotency = ECS("Idempotency Service")
            routing_engine = ECS("Routing Engine")
            ledger = ECS("Ledger")
            refunds_cb = ECS("Refunds & Chargebacks")

        with Cluster("Risk & Security"):
            fraud_engine = ECS("Fraud & Risk Engine")
            sca_service = ECS("3-D Secure / SCA")
            token_vault = Vault("Tokenization Vault")

    with Cluster("Acquirer & PSP Connectors"):
        with Cluster("Direct Rails"):
            visa_mc = ECS("Visa / Mastercard Acquirer")
            bank_rail = ECS("Bank Transfer Rail")

        with Cluster("Wallets & PSPs"):
            apple_pay = ECS("Apple Pay")
            google_pay = ECS("Google Pay")
            psp_primary = ECS("Third-Party PSP A")
            psp_secondary = ECS("Third-Party PSP B")

    with Cluster("Data"):
        with Cluster("Transactional Store"):
            primary_db = PostgreSQL("Primary Database")
            read_replica = PostgreSQL("Read Replica")
            cache = Redis("Cache")

        with Cluster("Streaming & Analytics"):
            msg_queue = SQS("Message Queue")
            event_stream = Kafka("Event Stream")
            data_warehouse = Redshift("Data Warehouse")

    with Cluster("Platform"):
        with Cluster("Security"):
            iam = IAM("Auth / IAM")
            secrets = SecretsManager("Secrets Manager")

        with Cluster("Observability"):
            monitoring = Prometheus("Monitoring")
            logging = Fluentd("Logging")
            alerting = Pagerduty("Alerting")

    with Cluster("Back Office"):
        with Cluster("Finance & Operations"):
            reconciliation = Lambda("Reconciliation")
            settlement = Lambda("Settlement")
            dashboard = ECS("Merchant Dashboard")

        with Cluster("Notifications"):
            email_notif = SNS("Email Notifications")
            sms_notif = SNS("SMS Notifications")
            webhook_dispatcher = Lambda("Webhook Dispatcher")

    [web_checkout, mobile_app] >> Edge(label="HTTPS") >> cdn
    cdn >> waf
    merchant_api >> Edge(label="REST API") >> waf
    waf >> api_gw
    api_gw >> Edge(label="auth") >> iam
    api_gw >> lb

    lb >> Edge(label="authorize") >> orchestrator
    lb >> Edge(label="refund") >> refunds_cb
    lb >> dashboard

    orchestrator >> Edge(label="idempotency") >> idempotency
    idempotency >> cache
    orchestrator >> Edge(label="fraud score") >> fraud_engine
    orchestrator >> Edge(label="3DS / SCA") >> sca_service
    orchestrator >> Edge(label="token lookup") >> token_vault
    orchestrator >> Edge(label="route") >> routing_engine
    orchestrator >> Edge(label="capture") >> ledger

    refunds_cb >> Edge(label="refund") >> routing_engine
    refunds_cb >> Edge(label="reversal") >> ledger

    routing_engine >> Edge(label="authorize") >> [visa_mc, bank_rail, apple_pay, google_pay, psp_primary, psp_secondary]
    routing_engine >> Edge(label="capture") >> [visa_mc, psp_primary, psp_secondary]
    [visa_mc, psp_primary, psp_secondary] >> Edge(label="webhook") >> api_gw

    [orchestrator, ledger, refunds_cb] >> primary_db
    primary_db >> Edge(label="replication") >> read_replica
    fraud_engine >> read_replica
    fraud_engine >> cache
    orchestrator >> msg_queue
    ledger >> event_stream
    event_stream >> data_warehouse

    event_stream >> reconciliation
    reconciliation >> Edge(label="settlement") >> settlement
    settlement >> Edge(label="settlement") >> [visa_mc, bank_rail]
    dashboard >> read_replica
    msg_queue >> [email_notif, sms_notif, webhook_dispatcher]
    webhook_dispatcher >> Edge(label="webhook") >> merchant_api

    [token_vault, routing_engine] >> Edge(label="secrets") >> secrets
    [orchestrator, ledger, routing_engine] - monitoring
    [orchestrator, api_gw, refunds_cb] - logging
    monitoring >> Edge(label="alert") >> alerting
