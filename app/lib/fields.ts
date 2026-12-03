import { ComponentType } from "react";
import TextInput from "@/app/components/Fields/TextInput";
import SelectInput from "@/app/components/Fields/SelectInput";
import ApiKeyInput from "@/app/components/Fields/ApiKeyInput";

export interface FieldConfig {
    label: string;
    key: string;
    help: string;
    fullWidth?: boolean;
    suffix_button?: string;
    readOnly?: boolean;
    options?: Record<string, string>;
}

export interface Field {
    config: FieldConfig;
    component: ComponentType<any>;
}

export const fieldKeys = [
    'api_key',
    'custom_domain',
    'port',
    'base_dir',
    'ae_title',
    'ip_address',
    'delete_after_success',
    'send_logs',
    'permissive_mode',
    'max_upload_attempts',
    'retry_base_seconds',
    'retry_cap_seconds',
    'disk_warn_mb',
    'disk_critical_mb',
    'setup_complete',
]

export const fields: Field[] = [{
    config: {
        label: 'Api Key',
        key: 'api_key',
        help: 'You can generate an api key in the account section of Aurabox',
        fullWidth: true,
    },
    component: ApiKeyInput
},{
    config: {
        label: 'Custom Aurabox domain',
        key: 'custom_domain',
        help: 'Leave blank to use Aurabox. To use another Aurabox server, such as staging, paste its full base URL, for example https://example.com.',
        fullWidth: true,
    },
    component: TextInput
},{
    config: {
        label: 'Port',
        key: 'port',
        help: 'Port where this is going to run',
    },
    component: TextInput
},{
    config: {
        label: 'AE Title',
        key: 'ae_title',
        help: 'AE Title used for the DICOM server. Will default to: BOUNCE',
    },
    component: TextInput
},{
    config: {
        label: 'IP Address',
        key: 'ip_address',
        help: 'Bind ip address for DICOM server, leave blank to bind to all interfaces',
    },
    component: TextInput
},{
    config: {
        label: 'Storage directory',
        key: 'base_dir',
        help: 'Local storage directory for bounce to use',
        suffix_button: 'Select a storage directory',
        readOnly: true,
        fullWidth: true,
    },
    component: TextInput
},{
    config: {
        label: 'Delete after upload',
        key: 'delete_after_success',
        help: 'Delete study from storage directory after successful upload',
        options: {
            'no' : 'No',
            'yes' : 'Yes',
        }
    },
    component: SelectInput
},{
    config: {
        label: 'Send logs to Aurabox team',
        key: 'send_logs',
        help: 'Help us by sending logs to Aurabox team',
        options: {
            'no' : 'No',
            'yes' : 'Yes',
        }
    },
    component: SelectInput
},{
    config: {
        label: 'Permissive mode (insecure)',
        key: 'permissive_mode',
        help: 'Accept DICOM associations from any calling AE title. Received studies are stored locally but are NOT forwarded to Aurabox. Intended for diagnostics only — disable in production.',
        fullWidth: true,
        options: {
            'no' : 'No',
            'yes' : 'Yes',
        }
    },
    component: SelectInput
}];

