<script lang="ts">
	import { resolve } from '$app/paths';
	import CircleCheckIcon from '@lucide/svelte/icons/circle-check';
	import AuthCard from '#lib/components/auth/auth-card.svelte';
	import NewPassword from '#lib/components/auth/new-password.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { m } from '#lib/paraglide/messages.js';

	let done = $state(false);
</script>

{#if done}
	<AuthCard title={m.reset_done_title()}>
		<Alert.Root>
			<CircleCheckIcon />
			<Alert.Description>{m.reset_done()}</Alert.Description>
		</Alert.Root>
		{#snippet footer()}
			<Button class="w-full" href={resolve('/login')}>{m.login_submit()}</Button>
		{/snippet}
	</AuthCard>
{:else}
	<NewPassword
		endpoint="/auth/password-reset/confirmation"
		title={m.reset_title()}
		description={m.reset_description()}
		submitLabel={m.reset_submit()}
		ondone={() => {
			done = true;
		}}
	/>
{/if}
