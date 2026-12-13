<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import NewPassword from '#lib/components/auth/new-password.svelte';
	import { m } from '#lib/paraglide/messages.js';
</script>

<NewPassword
	endpoint="/auth/invitation/acceptance"
	title={m.invite_title()}
	description={m.invite_description()}
	submitLabel={m.invite_submit()}
	ondone={() => goto(resolve('/(app)'))}
/>
