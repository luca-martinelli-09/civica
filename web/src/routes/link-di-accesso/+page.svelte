<script lang="ts">
	import EmailRequest from '#lib/components/auth/email-request.svelte';
	import { m } from '#lib/paraglide/messages.js';
</script>

<EmailRequest
	endpoint="/auth/magic-link"
	title={m.magic_title()}
	description={m.magic_description()}
/>
