<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import NewPassword from '#lib/components/auth/new-password.svelte';
	import { m } from '#lib/paraglide/messages.js';
</script>

<!-- la password scelta apre la sessione che attiva la verifica in due passaggi -->
<NewPassword
	endpoint="/platform/invitation/acceptance"
	minLength={12}
	hint={m.console_password_hint()}
	title={m.console_invite_title()}
	description={m.console_invite_description()}
	submitLabel={m.invite_submit()}
	ondone={() => goto(resolve('/console/accesso'))}
/>
